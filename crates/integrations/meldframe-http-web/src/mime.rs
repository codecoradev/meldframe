//! The content type and the caching rule of a file of the build, from its name alone.

/// `Cache-Control` of a file that may change under the same name.
pub const REVALIDATE: &str = "no-cache";

/// `Cache-Control` of a file whose name carries a hash of its content.
pub const IMMUTABLE: &str = "public, max-age=31536000, immutable";

/// The content type of a file name. With `X-Content-Type-Options: nosniff` the browser trusts this and nothing else, so a
/// script that is not `text/javascript` does not run and a stylesheet that is not `text/css` does not apply, and a type
/// that is not listed is `application/octet-stream`, which a browser saves and never runs.
pub fn content_type(name: &str) -> &'static str {
    let extension = match name.rsplit_once('.') {
        Some((_, ext)) => ext.to_ascii_lowercase(),
        None => String::new(),
    };
    match extension.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "wasm" => "application/wasm",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// How long a browser may keep a file. A file under `assets/` whose name ends in a dash and eight characters of a content
/// hash before the extension (what Vite writes: `assets/index-BEHkL9ju.js`) never changes under that name, so it is
/// immutable. Everything else, `index.html` first, is checked with the server on every use (the `ETag` makes that cheap).
pub fn cache_control(segments: &[String]) -> &'static str {
    let [first, .., last] = segments else {
        return REVALIDATE;
    };
    if first == "assets" && hashed(last) {
        IMMUTABLE
    } else {
        REVALIDATE
    }
}

fn hashed(name: &str) -> bool {
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return false;
    };
    if extension.eq_ignore_ascii_case("html") || extension.is_empty() {
        return false;
    }
    let bytes = stem.as_bytes();
    let Some(split) = bytes.len().checked_sub(9) else {
        return false;
    };
    bytes[split] == b'-'
        && bytes[split + 1..]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(path: &str) -> Vec<String> {
        path.split('/').map(String::from).collect()
    }

    #[test]
    fn the_types_the_editor_needs() {
        assert_eq!(content_type("index.html"), "text/html; charset=utf-8");
        assert_eq!(content_type("a.js"), "text/javascript; charset=utf-8");
        assert_eq!(content_type("a.mjs"), "text/javascript; charset=utf-8");
        assert_eq!(content_type("a.css"), "text/css; charset=utf-8");
        assert_eq!(content_type("m_bg.wasm"), "application/wasm");
        assert_eq!(content_type("inter.woff2"), "font/woff2");
        assert_eq!(content_type("i.svg"), "image/svg+xml");
        assert_eq!(content_type("a.PNG"), "image/png");
    }

    #[test]
    fn no_extension_or_an_unknown_one_is_a_download() {
        for name in ["README", "a.exe", "a.", ".", "a.wasm.bak", "a.html.x"] {
            assert_eq!(content_type(name), "application/octet-stream", "{name}");
        }
        assert_eq!(content_type("a.html.txt"), "text/plain; charset=utf-8");
    }

    #[test]
    fn hashed_assets_are_immutable_and_nothing_else_is() {
        assert_eq!(cache_control(&seg("assets/index-BEHkL9ju.js")), IMMUTABLE);
        assert_eq!(
            cache_control(&seg("assets/inter-latin-Dx4kXJAl.woff2")),
            IMMUTABLE
        );
        assert_eq!(cache_control(&seg("assets/a-_-_-_-_-.css")), IMMUTABLE);
        assert_eq!(cache_control(&seg("index.html")), REVALIDATE);
        assert_eq!(cache_control(&seg("assets/index.js")), REVALIDATE);
        assert_eq!(cache_control(&seg("assets/index-short.js")), REVALIDATE);
        assert_eq!(cache_control(&seg("assets/x-BEHkL9ju.html")), REVALIDATE);
        assert_eq!(cache_control(&seg("other/index-BEHkL9ju.js")), REVALIDATE);
        assert_eq!(cache_control(&seg("index-BEHkL9ju.js")), REVALIDATE);
        assert_eq!(cache_control(&seg("assets/index-BEHkL9j!.js")), REVALIDATE);
        assert_eq!(cache_control(&seg("assets/-BEHkL9ju.js")), IMMUTABLE);
        assert_eq!(cache_control(&[]), REVALIDATE);
    }
}
