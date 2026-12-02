//! What the panel and the manage view draw from the app layer: the panel the app layer built, the manage state, and the one selected node.

use meldframe_app_model::{AppLimits, AppState, ManageState, VariablesIo, VariablesPanel};

/// What the panel draws from the app layer.
#[derive(Debug, Clone, Copy)]
pub struct View<'a> {
    /// The panel the app layer built: empty while the panel is closed.
    pub panel: &'a VariablesPanel,
    /// The manage view: whether it is open, the collection it shows and its forms.
    pub manage: &'a ManageState,
    /// The Import variables and Export variables dialogs: whether the import is open, what it came to, and the text of the export.
    pub io: &'a VariablesIo,
    /// What the app layer limits: the most variables an import takes.
    pub limits: &'a AppLimits,
    /// The one selected node, which the bind buttons act on; none for no selection or several.
    pub target: Option<&'a str>,
}

impl<'a> View<'a> {
    pub fn of(state: &'a AppState) -> View<'a> {
        View {
            panel: &state.variables,
            manage: &state.manage,
            io: &state.variables_io,
            limits: &state.limits,
            target: match state.selection.as_slice() {
                [id] => Some(id),
                _ => None,
            },
        }
    }
}
