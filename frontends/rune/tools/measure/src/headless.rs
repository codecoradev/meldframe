//! The desktop shell on Rune's headless runtime: no window, no GPU, no socket. It is what C4 and C6 can run here. A frame of this
//! runtime does the CPU part of a frame (the view, the layout of the elements, the instances) and presents nothing, so a time
//! read from it is never the frame interval of a real window.

use meldframe_desktop::{State, headless};
use meldframe_protocol::Node;
use rune::Runtime;

/// The shell on `nodes` in a headless runtime at scale 1, the first frame already run, with the bundled font only.
pub fn runtime(nodes: Vec<Node>) -> Runtime<State> {
    headless::runtime(move || State::with_nodes(nodes.clone(), true))
}

/// Renders the shell on `nodes` to the PNG `out` with Rune's own headless renderer, on the adapter wgpu finds (the one
/// `VK_ICD_FILENAMES` names, for a software run), and returns the milliseconds it took, adapter start-up included.
pub fn snap(nodes: Vec<Node>, out: &std::path::Path) -> Result<f64, String> {
    let t = std::time::Instant::now();
    headless::snap(move || State::with_nodes(nodes.clone(), true), out)?;
    Ok(t.elapsed().as_secs_f64() * 1e3)
}
