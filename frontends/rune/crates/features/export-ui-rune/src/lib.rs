//! The Export section of the Rune front end (E8.3.7): for the one selected frame, the scale of a PNG, Export as PNG, and the button
//! that opens the dialog of the HTML. It is the Rune copy of `ExportSection` in `packages/web-export` and draws what `AppState` says
//! (`export.target`, `export.png`, `limits`) and sends [`Out`]: the actions of the app layer (`SetScale`, `Export`, `OpenExport`).
//!
//! The crate holds no state of the product and no rule (U2). Which node can be exported, the scale, the plan (the file name, the size
//! in pixels, the refusal for size and the largest scale that fits), the limit and the scales offered are the app layer's; the name of
//! the file and of the frame were made safe once where they entered it (rule U9), so nothing here cleans a text. The words of the
//! plan are the view's and are in [`words`].

mod keys;
mod section;
/// The words of the section: a scale, and the plan of a PNG in words.
pub mod words;

pub use section::{Props, section};
pub use words::{png_text, scale_id, scale_label};

use meldframe_app_model::Action;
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
}
