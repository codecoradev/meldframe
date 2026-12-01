//! The Export section and dialog of the Rune front end (E8.3.7): for the one selected frame, the scale of a PNG, Export as PNG and the
//! button that opens the dialog; and the dialog, with the HTML (its style, its file, the preview, the report), the PNG, Copy and Save. It
//! is the Rune copy of `packages/web-export` and draws what `AppState` says (`export`, `limits`, `activity`) and sends [`Out`]: an
//! action for the app layer, a change of the dialog's own view state ([`ExportUi`], held by the host), or a copy or a save that the
//! host's platform services carry out (`meldframe-io-core`, rule L6), all through [`ExportUi::handle`].
//!
//! The crate holds no state of the product and no rule (U2). Which node can be exported, the scale, the plan (the file name, the size
//! in pixels, the refusal for size and the largest scale that fits), the limit and the scales offered are the app layer's; the name of
//! the file and of the frame were made safe once where they entered it (rule U9), so nothing here cleans a text. The words of the
//! plan are the view's and are in [`words`].

mod dialog;
mod html;
mod keys;
mod report;
mod section;
mod ui;
/// The words of the section: a scale, and the plan of a PNG in words.
pub mod words;

pub use dialog::{DialogProps, dialog};
pub use section::{Props, section};
pub use ui::{ExportUi, Io, Said, Shown, Tab, View};
pub use words::{png_text, scale_id, scale_label};

use meldframe_app_model::{Action, ExportFormat};
use std::rc::Rc;

/// How the section hands a request to the host.
pub type Send<S> = Rc<dyn Fn(&mut S, Out)>;

/// What a control of the section asks the host for.
#[derive(Debug, Clone)]
#[allow(
    clippy::large_enum_variant,
    reason = "short-lived values, as `Action` itself; boxing would leak into every handler"
)]
pub enum Out {
    /// An action for the app layer.
    Action(Action),
    /// The tab of the dialog (view state).
    Tab(Tab),
    /// The file the HTML tab shows (view state).
    Shown(Shown),
    /// The style of the HTML: an action for the app layer, and the view starts again on the HTML file.
    Format(ExportFormat),
    /// Copy the file shown to the clipboard.
    Copy,
    /// Save the file shown through the file dialog.
    Save,
    /// Close the dialog and show the Activity tab of the right card.
    Review,
}
