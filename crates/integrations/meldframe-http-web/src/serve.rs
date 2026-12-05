//! The router: `GET` and `HEAD` for the files of one directory, and a refusal for everything else.

use crate::headers::layer;
use crate::mime::{cache_control, content_type};
use crate::path::{self, Refusal, Target};
use crate::range::{self, Asked};
use crate::reply;
use crate::site::Site;
use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::header::{
    ACCEPT_RANGES, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, ETAG, IF_NONE_MATCH,
    IF_RANGE, RANGE,
};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::Response;
use futures_util::stream;
use std::io::{self, SeekFrom};
use std::time::UNIX_EPOCH;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

/// The size of one read of a file: a request holds this much of a file in memory, not the file.
const CHUNK: u64 = 64 * 1024;

impl Site {
    /// The router of the site: every path is looked up in the directory, and nothing is a route of its own. It is a
    /// router with a fallback only, so it is meant to be given to `fallback_service` of the server's router, behind the API
    /// routes. Every response it makes carries the site's headers.
    pub fn router(&self) -> Router {
        let routes = Router::new().fallback(handle).with_state(self.clone());
        layer(routes, self.headers().clone())
    }
}

async fn handle(State(site): State<Site>, request: Request) -> Response {
    let method = request.method().clone();
    if method != Method::GET && method != Method::HEAD {
        return reply::method_not_allowed(&method);
    }
    let segments = match path::parse(request.uri().path()) {
        Ok(Target::Root) => vec!["index.html".to_string()],
        Ok(Target::File(segments)) => segments,
        Ok(Target::Directory) | Err(Refusal::Hidden) => return reply::not_found(&method),
        Err(Refusal::Malformed) => return reply::bad_request(&method),
        Err(Refusal::TooLong) => return reply::too_long(&method),
    };
    let file = match open(&site, &segments).await {
        Ok(file) => file,
        Err(Opened::Missing) => return reply::not_found(&method),
        Err(Opened::Failed) => return reply::internal(&method),
    };
    send(&method, request.headers(), &segments, file).await
}

enum Opened {
    Missing,
    Failed,
}

/// Finds the file: the path is joined to the directory, every symlink is resolved, and the result must still be inside the
/// directory, must not pass through a name that starts with a dot and must be a regular file. The check is on the file
/// that is opened (its own metadata), so the answer does not change between the check and the read.
async fn open(site: &Site, segments: &[String]) -> Result<File, Opened> {
    let root = &site.inner.root;
    let mut wanted = root.clone();
    for segment in segments {
        wanted.push(segment);
    }
    // Any failure to resolve (a missing name, a loop of symlinks, a name too long, no right to look) is "not there".
    let real = tokio::fs::canonicalize(&wanted)
        .await
        .map_err(|_| Opened::Missing)?;
    let inside = real.strip_prefix(root).map_err(|_| Opened::Missing)?;
    let hidden = inside
        .components()
        .any(|c| c.as_os_str().to_string_lossy().starts_with('.'));
    if hidden {
        return Err(Opened::Missing);
    }
    let file = File::open(&real).await.map_err(|e| match e.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied => Opened::Missing,
        _ => Opened::Failed,
    })?;
    let meta = file.metadata().await.map_err(|_| Opened::Failed)?;
    if !meta.is_file() {
        return Err(Opened::Missing);
    }
    Ok(file)
}

/// The tag of a file: its length and the time it was changed, both exact. A file without a time gets none.
fn etag(meta: &std::fs::Metadata) -> Option<String> {
    let nanos = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some(format!("\"{:x}-{:x}\"", meta.len(), nanos))
}

/// True when `If-None-Match` names this tag (a weak tag matches a strong one, as for a read) or is `*`.
fn not_modified(headers: &HeaderMap, tag: &str) -> bool {
    let Some(value) = headers.get(IF_NONE_MATCH).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    value.split(',').map(str::trim).any(|candidate| {
        candidate == "*" || candidate.strip_prefix("W/").unwrap_or(candidate) == tag
    })
}

async fn send(
    method: &Method,
    request: &HeaderMap,
    segments: &[String],
    mut file: File,
) -> Response {
    let Ok(meta) = file.metadata().await else {
        return reply::internal(method);
    };
    let len = meta.len();
    let tag = etag(&meta);
    let name = segments.last().map_or("", String::as_str);
    let cache = cache_control(segments);

    if let Some(tag) = &tag
        && not_modified(request, tag)
    {
        let mut response = Response::new(Body::empty());
        *response.status_mut() = StatusCode::NOT_MODIFIED;
        let headers = response.headers_mut();
        headers.insert(ETAG, tag.parse().expect("hex and quotes"));
        headers.insert(CACHE_CONTROL, cache.parse().expect("static"));
        return response;
    }

    // A range is honoured unless `If-Range` names another version of the file than the one here.
    let range_applies = match (request.get(IF_RANGE), &tag) {
        (None, _) => true,
        (Some(v), Some(tag)) => v.to_str().is_ok_and(|v| v == tag),
        (Some(_), None) => false,
    };
    let asked = match request.get(RANGE).and_then(|v| v.to_str().ok()) {
        Some(value) if range_applies => range::parse(value, len),
        _ => Asked::Whole,
    };
    let (status, start, count) = match asked {
        Asked::Whole => (StatusCode::OK, 0, len),
        Asked::Part { start, end } => (StatusCode::PARTIAL_CONTENT, start, end - start + 1),
        Asked::Unsatisfiable => return reply::range_not_satisfiable(method, len),
    };
    if start > 0 && file.seek(SeekFrom::Start(start)).await.is_err() {
        return reply::internal(method);
    }

    let body = if method == Method::HEAD {
        Body::empty()
    } else {
        Body::from_stream(chunks(file, count))
    };
    let mut response = Response::new(body);
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, content_type(name).parse().expect("static"));
    headers.insert(CONTENT_LENGTH, count.into());
    headers.insert(ACCEPT_RANGES, "bytes".parse().expect("static"));
    headers.insert(CACHE_CONTROL, cache.parse().expect("static"));
    if let Some(tag) = tag {
        headers.insert(ETAG, tag.parse().expect("hex and quotes"));
    }
    if status == StatusCode::PARTIAL_CONTENT {
        let value = format!("bytes {start}-{}/{len}", start + count - 1);
        headers.insert(CONTENT_RANGE, value.parse().expect("ascii"));
    }
    response
}

/// `count` bytes of `file` from where it is, in reads of [`CHUNK`]. A file that ends early (it was cut while it was sent)
/// is an error, so the connection is dropped and a short body is never taken for a whole one.
fn chunks(
    file: File,
    count: u64,
) -> impl futures_util::Stream<Item = Result<Bytes, io::Error>> + Send + 'static {
    stream::unfold((file, count), |(mut file, left)| async move {
        if left == 0 {
            return None;
        }
        let want = usize::try_from(left.min(CHUNK)).unwrap_or(CHUNK as usize);
        let mut buf = vec![0u8; want];
        match file.read(&mut buf).await {
            Ok(0) => Some((Err(io::ErrorKind::UnexpectedEof.into()), (file, 0))),
            Ok(n) => {
                buf.truncate(n);
                Some((Ok(Bytes::from(buf)), (file, left - n as u64)))
            }
            Err(e) => Some((Err(e), (file, 0))),
        }
    })
}
