//! What a control of the section or the dialog asks the host for ([`Out`]), and how it hands the request over ([`Send`]).

use crate::state::{Shown, Tab};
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
