//! The paths and bodies of the routes a shell calls, written once for the native and the browser client: the snapshot, the
//! live socket and the op. The routes behind the other effects are in [`crate::routes`].

use meldframe_app_model::OutOp;

/// The tool that applies a list of commands; the server registers it for every transport.
pub const TOOL: &str = "apply_commands";

/// Percent-encode a path segment the way `encodeURIComponent` does (the unreserved characters stay).
pub fn segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `GET`: the snapshot the live stream continues after.
pub fn snapshot_path(file: &str) -> String {
    format!("/v1/files/{}", segment(file))
}

/// `GET` with an upgrade: the live socket of `file`, from the change after `after` on.
pub fn live_path(file: &str, after: u64) -> String {
    format!("/v1/live/{}?after={after}", segment(file))
}

/// `GET`: the ops after number `after`, one page of them (the polling fallback of a connection that cannot keep the live
/// socket). The cursor is the number of the last op applied, never 0 for a client that holds a file.
pub fn changes_path(file: &str, after: u64) -> String {
    format!("/v1/files/{}/changes?after={after}", segment(file))
}

/// `POST`: the route that carries out one op.
pub fn ops_path(file: &str) -> String {
    format!("/v1/files/{}/tools/{TOOL}", segment(file))
}

/// `POST`: the route that takes the raw bytes of one image. The server tells the type from the bytes, so the request says
/// [`UPLOAD_CONTENT_TYPE`] and nothing the page claims about the file.
pub fn upload_path() -> &'static str {
    "/v1/assets"
}

/// The type an upload says it has: bytes, whatever the page thinks they are.
pub const UPLOAD_CONTENT_TYPE: &str = "application/octet-stream";

/// The body of the request for one op: its key (the server applies a key once), the command and what it depends on.
pub fn op_body(op: &OutOp) -> String {
    serde_json::json!({
        "ops": [{ "key": op.key, "command": op.command, "deps": op.deps }]
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_name_is_one_encoded_segment() {
        assert_eq!(segment("my file/é"), "my%20file%2F%C3%A9");
        assert_eq!(segment("file_dev-1.x"), "file_dev-1.x");
    }

    #[test]
    fn the_routes_of_a_file() {
        assert_eq!(snapshot_path("a b"), "/v1/files/a%20b");
        assert_eq!(live_path("a b", 12), "/v1/live/a%20b?after=12");
        assert_eq!(changes_path("a b", 12), "/v1/files/a%20b/changes?after=12");
        assert_eq!(ops_path("a b"), "/v1/files/a%20b/tools/apply_commands");
        assert_eq!(upload_path(), "/v1/assets");
        assert_eq!(UPLOAD_CONTENT_TYPE, "application/octet-stream");
    }
}
