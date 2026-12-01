//! What the panel and the manage view draw from the app layer: the panel the app layer built, the manage state, and the one selected node.

use meldframe_app_model::{AppState, ManageState, VariablesPanel};

/// What the panel draws from the app layer.
#[derive(Debug, Clone, Copy)]
pub struct View<'a> {
    /// The panel the app layer built: empty while the panel is closed.
    pub panel: &'a VariablesPanel,
    /// The manage view: whether it is open, the collection it shows and its forms.
    pub manage: &'a ManageState,
    /// The one selected node, which the bind buttons act on; none for no selection or several.
    pub target: Option<&'a str>,
}

impl<'a> View<'a> {
    pub fn of(state: &'a AppState) -> View<'a> {
        View {
            panel: &state.variables,
            manage: &state.manage,
            target: match state.selection.as_slice() {
                [id] => Some(id),
                _ => None,
            },
        }
    }
}
