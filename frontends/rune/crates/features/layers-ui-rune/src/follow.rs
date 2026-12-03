//! What the list does when the selection changes somewhere else: reveal the newest selected node's row. The list draws only the rows
//! in view, so a node picked on the canvas has a row that is not drawn until the list is scrolled to it; the toolkit scrolls to a
//! row by its key whether or not the row is drawn, and this is the one rule of when to ask and for which row.

use rune::Tx;

/// The key of the row of a node: what `layers_panel` gives each row and what a request to scroll to it names.
pub fn row_key(id: &str) -> String {
    format!("layer-{id}")
}

/// The selection the list has followed, as its length and its newest node: the one id the rule reads, so a poll on a selection that did
/// not change compares two numbers and a string and copies nothing, however many nodes a marquee took. View state of the shell: the app
/// layer knows no scroll offset, and the panel is rebuilt on every frame, so what was already shown is kept beside it, as the text of a
/// field is.
#[derive(Debug, Default, Clone)]
pub struct Follow {
    seen: Option<(usize, String)>,
}

impl Follow {
    /// The row to reveal for this selection, once for each change of it. It is the node the app layer lists last: the one added to the
    /// selection, or the last of a marquee. Nothing for no selection, which is also forgotten, so that a node selected again after the
    /// list was scrolled away is shown again. A node with no row (inside a folded node) is asked for like any other: the toolkit
    /// finds no such row and scrolls nothing, and the selection is marked followed all the same: a node picked while the panel is closed,
    /// or inside a node that is folded, is not revealed when the panel opens or the node is unfolded later (a known gap).
    pub fn target(&mut self, selection: &[String]) -> Option<String> {
        let now = selection.last();
        let same = match (&self.seen, now) {
            (Some((len, last)), Some(id)) => *len == selection.len() && last == id,
            (None, None) => true,
            _ => false,
        };
        if same {
            return None;
        }
        self.seen = now.map(|id| (selection.len(), id.clone()));
        now.map(|id| row_key(id))
    }

    /// [`Follow::target`] as a request to scroll the nearest list just far enough to show the row (nothing moves for a row in view).
    /// A shell calls it after every dispatch.
    pub fn reveal(&mut self, selection: &[String], tx: &mut Tx) {
        if let Some(key) = self.target(selection) {
            tx.scroll_into_view(key);
        }
    }
}
