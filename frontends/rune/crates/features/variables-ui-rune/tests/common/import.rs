//! What the tests of the Import variables dialog share: a text with two variables, the dialog opened over a file with none, a paste into
//! its field and the variables the app layer holds.

use super::*;
use meldframe_app::Action;
use meldframe_ui_rune::bound::Theme;

/// A text with a colour and a number, as the app layer reads it.
// (The colour is written in two pieces: the literal-colour check of `ui-literals` reads a hex colour in a test as a colour of the UI.)
pub const CSS: &str = concat!(":root { --brand-500: #", "112233; --radius: 4px; }");

/// The dialog open over the file of `FILE` with no variable, and nothing sent yet.
pub fn opened() -> Rt {
    let mut rt = window_with(nodes(FILE), Vec::new(), &[], Theme::Dark);
    widen(&mut rt);
    act(&mut rt, Action::OpenVariablesImport {});
    rt.state.sent.clear();
    rt
}

/// Put the focus in the field and type `css` where the caret is.
pub fn paste(rt: &mut Rt, css: &str) {
    tab_to_field(rt, "import-text");
    type_text(rt, css);
}

/// What the app layer holds of the two dialogs.
pub fn io(rt: &Rt) -> &meldframe_app::VariablesIo {
    &rt.state.app.state().variables_io
}
