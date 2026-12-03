//! The Export section of the Design side and the Export dialog (E8.3.7): the panel of `export-ui-rune` drawn from `AppState`.
//!
//! They are drawn from `AppState::export`, `limits` and the count to review. The section is for the one selected frame; the dialog is the
//! app layer's state (`export.dialog`) and is mounted whether the card shows or not.
//!
//! A request of the section or the dialog is an `Out` that `ExportUi::handle` turns into actions for the app layer, and into a copy
//! or a save for the platform. The platform's services are the null adapters of `meldframe-io-core` (rule L6): no os adapter for the
//! clipboard or the file dialog exists in the Rune workspace, so Copy and Save answer in the view's words that they cannot, and the
//! real adapters are a later slice (E8.3.8). The PNG is an `Effect::Raster` that the transport has no one to carry out (the network
//! half drops it, as `meldframe-net` says): Export as PNG asks and no file is made.

use crate::State;
use export_ui_rune::{DialogProps, Io, Out, Props, dialog, section};
use meldframe_io_core::{NullClipboard, NullFileSave};
use meldframe_ui_rune::THEME;
use rune::El;

/// What a request of the section or the dialog comes to: the view state changes, the platform answers, and the actions go on.
fn handle(s: &mut State, out: Out) {
    let io = Io {
        files: &NullFileSave,
        clipboard: &NullClipboard,
    };
    let actions = s
        .panels
        .export
        .handle(out, s.app.state().export.dialog.as_ref(), io);
    for action in actions {
        s.act(action);
    }
}

/// The section, for a selected frame; nothing for a selection that has no frame to export.
pub(crate) fn section_of(state: &State) -> Option<El> {
    let s = state.app.state();
    section(
        Props {
            theme: THEME,
            export: &s.export,
            limits: &s.limits,
        },
        handle,
    )
}

/// The dialog, in `layer` while the app layer holds one.
pub(crate) fn dialog_of(state: &State, layer: &mut Vec<El>) {
    let s = state.app.state();
    dialog(
        DialogProps {
            theme: THEME,
            export: &s.export,
            limits: &s.limits,
            unreviewed: s.activity.unreviewed_count,
            ui: &state.panels.export,
        },
        handle,
        layer,
    );
}
