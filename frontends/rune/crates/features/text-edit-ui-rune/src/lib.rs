//! The text field of the Rune front end (E8.3.8): the field laid over a text node while its text is edited. The field keeps what a
//! field keeps: the keystrokes, the caret and selection, and the composition of an input method, all in a `rune::TextEdit` (the draft,
//! [`TextUi`]). Begin, commit and cancel are the app layer's (`AppState::text_edit`, `Action::TextEdit`, audit finding T12): this crate
//! reads the state, draws the field at the node's box on the canvas, and sends a commit or a cancel. It holds no rule of the editor:
//! whether an unchanged text makes a step, which node an edit can open on, and what happens to an edit whose node was deleted are
//! `meldframe-app`'s.
//!
//! ```text
//! after every dispatch:   ui.sync(app.state())
//! in the view:            field(&ui, &app, theme, |s| s.ui.edit_mut(), |s, action| s.act(action))
//! ```
//!
//! # What the field contract is
//!
//! - It opens with the text the app layer holds, all selected, and the focus in it (the web copy's field does the same).
//! - A keystroke, a paste or marked text sends nothing. Cmd or Ctrl and Return, and leaving the field, send one commit with the text
//!   typed (marked text that is not finished is not in it); Escape sends a cancel. Return is a line break.
//! - Return and Escape while an input method has marked text are the input method's: Rune consumes them first.
//! - A paste puts the text of the clipboard into the draft and nothing else: files and an image alone insert nothing here.
//! - The field is at the node's rectangle through the camera, with the node's font size times the zoom, its weight and the line
//!   height the layout core pins. The text is drawn left aligned whatever the node's alignment is (the kit's `TextArea` does not
//!   offer one), and a text that wraps makes the field taller, up to a number of lines after which it scrolls.
//!
//! # What the cap is
//!
//! The text of a node is content of the file, so the field neither cleans nor caps it (rule U9 is about text that comes from outside
//! to be displayed). The file refuses a text of more than 20,000 characters at the commit; the app layer raises the refusal once
//! (`Event::Refused`, `limit`) and leaves the edit open on the same node and text, so the draft is not lost: the person can shorten it
//! and commit again, press again (the file says no again) or cancel with Escape. [`TextUi::sync`] keeps the draft while the edit stays
//! open on the same node. `tests/refused.rs` pins that. The desktop shell shows no event, so it shows no notice of the refusal.
//!
//! # What is proven, and what is not
//!
//! Proven in the headless Rune runtime with the real app layer: the contract above, the place, the tree and the names. Not proven: a real
//! input method (the runtime is sent `Ime` events), the clipboard of a real system, a screen reader, a real GPU, the pixels of the caret,
//! the selection and the focus ring, and the shell.

mod draft;
mod field;
mod style;

pub use draft::TextUi;
pub use field::{FIELD_KEY, INPUT_KEY, LAYER_KEY, NAME, field};
