//! The Export section of the Design side and the Export dialog (E8.3.7): the panel of `export-ui-rune` drawn from `AppState`.
//!
//! They are drawn from `AppState::export`, `limits` and the count to review. The section is for the one selected frame; the dialog is the
//! app layer's state (`export.dialog`) and is mounted whether the card shows or not.
//!
//! A request of the section or the dialog is an `Out` that `ExportUi::handle` turns into actions for the app layer, and into a copy
//! or a save for the platform. The platform's services are the adapters of [`ExportIo`] (rule L6): the null ones of
//! `meldframe-io-core` unless a host gives others with [`State::set_export_io`], so on the desktop Copy and Save answer in the view's
//! words that they cannot, and the browser shell (`apps/web-rune`) gives the adapters of the browser's download and clipboard. The
//! PNG is an `Effect::Raster` that the transport has no one to carry out (the network half drops it, as `meldframe-net` says): where
//! the host says there is no PNG (`ExportIo::png_unavailable`, the browser build) the buttons are off and the line says so.

use crate::State;
use export_ui_rune::{DialogProps, Io, Out, Props, dialog, section};
use meldframe_io_core::{Clipboard, FileSave, NullClipboard, NullFileSave};
use rune::El;
use std::rc::Rc;

/// What the platform gives the Export section and dialog: where a file is saved, where text is copied, and whether a PNG can be drawn.
#[derive(Clone)]
pub struct ExportIo {
    files: Rc<dyn FileSave>,
    clipboard: Rc<dyn Clipboard>,
    png_unavailable: Option<&'static str>,
}

impl ExportIo {
    /// The services of a platform. `png_unavailable` is the words the PNG controls say when it cannot draw one, none when it can.
    pub fn new(
        files: Rc<dyn FileSave>,
        clipboard: Rc<dyn Clipboard>,
        png_unavailable: Option<&'static str>,
    ) -> ExportIo {
        ExportIo {
            files,
            clipboard,
            png_unavailable,
        }
    }
}

impl Default for ExportIo {
    /// No file dialog, no clipboard, and a PNG that is asked for as an effect (the desktop's state of things).
    fn default() -> ExportIo {
        ExportIo::new(Rc::new(NullFileSave), Rc::new(NullClipboard), None)
    }
}

impl std::fmt::Debug for ExportIo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExportIo")
            .field("png_unavailable", &self.png_unavailable)
            .finish_non_exhaustive()
    }
}

impl State {
    /// Give the Export section and dialog the platform's services (the browser shell does, at start). A copy that the platform answers
    /// later is brought back with [`State::receive`] (`Incoming::Copied`).
    pub fn set_export_io(&mut self, io: ExportIo) {
        self.export_io = io;
    }
}

/// What a request of the section or the dialog comes to: the view state changes, the platform answers, and the actions go on.
fn handle(s: &mut State, out: Out) {
    let io = Io {
        files: &*s.export_io.files,
        clipboard: &*s.export_io.clipboard,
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
            theme: state.theme,
            export: &s.export,
            limits: &s.limits,
            png_unavailable: state.export_io.png_unavailable,
        },
        handle,
    )
}

/// The dialog, in `layer` while the app layer holds one.
pub(crate) fn dialog_of(state: &State, layer: &mut Vec<El>) {
    let s = state.app.state();
    dialog(
        DialogProps {
            theme: state.theme,
            export: &s.export,
            limits: &s.limits,
            unreviewed: s.activity.unreviewed_count,
            ui: &state.panels.export,
            png_unavailable: state.export_io.png_unavailable,
        },
        handle,
        layer,
    );
}
