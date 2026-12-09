//! The access screens of the Rune front end (ADR-0022 slice 19b for the Rune web page): the bar of Approvals, Connected agents and
//! Sign out that a signed-in person gets, and the two screens it opens, drawn as the kit's dialogs. It is the Rune copy of
//! `packages/web-access` (whose words it keeps) and draws what `AppState::access` says: the sign-in session, the grants of the Connected
//! agents screen and the approvals that wait for the person.
//!
//! The crate holds no state of the product and no rule (U2). Which rows show and in which order (pending, active, ended), the three tier
//! lines with their words and which of them can be switched (Read is always in), the buttons a row has and none while its answer is out,
//! the approvals that are pending and not past their time, the 5 second read of an open screen and the 401 that signs the person out are
//! `meldframe-app-access`'s, and a press is an [`Out`]: an `Action::Access` for the app layer ([`Out::action`]). The texts that come from
//! the server (a client's label, an actor, a file, a node id) were made safe and capped once where they enter the app layer (rule U9), so
//! nothing here cleans a text; every element that shows one breaks it anywhere, so a long unbroken string stays in its box. A refusal
//! is told by its code and never by the server's sentence ([`refusal_words`]).
//!
//! The screens are the app layer's state (`access.agents.open`, `access.approvals.open`): the host mounts [`agents_dialog`] and
//! [`approvals_dialog`] in the layer above the page whether anything else is drawn, and Escape, the Close button and a press on the scrim
//! ask for the close ([`meldframe_app::AccessOp::Hide`]). The host keeps one [`PanelUi`] (the line the status region says) and tells it
//! what was sent and what each dispatch raised.
//!
//! The bar is drawn for a person only (`meldframe_app::access_view::is_person`): the way into each screen is a button, and the number of approvals that wait and of
//! agents that ask is shown on it once the app layer has read them (a screen reads when it is opened, and again every five seconds while
//! it stays open, so a count is as old as the last read).

mod agents;
mod approvals;
mod bar;
/// Test support: the keys the screens give their parts, which the tests ask the tree for. Not an interface for a host.
#[doc(hidden)]
pub mod keys;
mod screen;
mod ui;
mod words;

pub use agents::agents_dialog;
pub use approvals::approvals_dialog;
pub use bar::{Send, bar};
pub use ui::{Out, PanelUi, Props};
pub use words::{GENERAL, LOAD_FAILED, WORDS, kind_words, refusal_words, status_words, when};
