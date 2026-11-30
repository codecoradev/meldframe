//! Fetching the snapshot of a file with the blocking client; what an answer means is `meldframe_net_core::of_answer`.

use crate::http::Http;
use meldframe_net_core::{Loaded, Method, Problem, of_answer, snapshot_path};

/// Fetch the file.
pub fn load(http: &Http, file: &str) -> Result<Loaded, Problem> {
    of_answer(http.call(Method::Get, &snapshot_path(file), None))
}
