//! The words of the panel: how many variables match, and what it says in place of a list.
//!
//! The rules behind them (what matches a search, what is listed) are the app layer's: they arrive as data and this words them.

use meldframe_app_model::VariablesPanel;

/// How many variables match the search, of how many there are: `3 of 12`.
pub fn count_line(p: &VariablesPanel) -> String {
    format!("{} of {}", p.matched, p.total)
}

/// What the panel says in place of a list: nothing in the file, or nothing that matches.
pub fn empty_line(p: &VariablesPanel) -> Option<&'static str> {
    if p.total == 0 {
        Some("This file has no variables yet. An agent can import variables or add them.")
    } else if p.matched == 0 {
        Some("No variable matches the search.")
    } else {
        None
    }
}
