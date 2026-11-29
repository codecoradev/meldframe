//! The named states: a scene file `<name>.json` of the scenes directory holds the nodes of a file and, optionally, the steps of
//! its scripted input.

use crate::script::Step;
use meldframe_protocol::Node;
use serde::Deserialize;
use std::path::Path;

/// A state: the nodes the app is loaded with, and the steps replayed on it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub steps: Vec<Step>,
}

/// The names of the states in `dir`, sorted.
pub fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            name.strip_suffix(".json").map(str::to_owned)
        })
        .collect();
    names.sort();
    names
}

/// The state `name` of `dir`. A name is letters, digits, `-` and `_`, so it cannot leave the directory.
pub fn load(dir: &Path, name: &str) -> Result<Scene, String> {
    let plain = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let path = dir.join(format!("{name}.json"));
    if !plain || !path.is_file() {
        return Err(format!(
            "no state named {name:?} in {}; the states are: {}",
            dir.display(),
            names(dir).join(", ")
        ));
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}
