//! The scene file: the nodes a page opens on.
//!
//! The format is the one of the states of `tools/snap` (`{"nodes": [...]}`); a
//! `steps` list in it is the harness's scripted input and means nothing to a page, so it is left unread.

use meldframe_desktop::State;
use meldframe_protocol::Node;
use serde::Deserialize;

/// The most text a scene file may have. A file served beside the page is the developer's, and this stops a wrong URL (an HTML
/// page, a download) from being parsed to the end.
pub const MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Deserialize)]
struct Scene {
    nodes: Vec<Node>,
}

/// The shell on the scene `text` holds: the app layer loaded with its nodes and no connection to a server.
pub fn state_from_scene(text: &str) -> Result<State, String> {
    if text.len() > MAX_BYTES {
        return Err(format!("the scene file is over {MAX_BYTES} bytes"));
    }
    let scene: Scene =
        serde_json::from_str(text).map_err(|e| format!("the scene file is not a scene: {e}"))?;
    State::standalone(scene.nodes).map_err(|e| format!("the scene file does not load: {e}"))
}
