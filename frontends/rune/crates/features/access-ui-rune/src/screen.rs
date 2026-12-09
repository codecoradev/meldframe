//! What the two screens share: the dialog around the rows (its title and words, the status region, the failed read and the empty list)
//! and the parts of a row, a text that breaks anywhere and a small button that sends one step.

use crate::bar::Send;
use crate::ui::Out;
use crate::{Props, keys};
use meldframe_app::{AccessOp, AccessScreen};
use meldframe_ui_rune::bound::{self, Colour, Theme, colour, radius, size, space};
use meldframe_ui_rune::controls::{Button, Dialog, Kit, Size, Variant};
use rune::{El, ScrollSpec, col, row, text};
use std::rc::Rc;

/// The most the rows are high before they scroll, in points: a dialog is as high as its content and the window caps it, so a long list
/// scrolls in its own box and the title and the status stay where they are.
const LIST_HEIGHT: f32 = size::CHAT + size::LAYERS;

/// The width of both screens: the two cards of the Activity side by side, as the manage view of the Variables section.
const WIDTH: f32 = size::ACTIVITY * 1.5;

/// A line of words under the title or in a row: one style for the text of a row, breaking anywhere, so a long unbroken label of an agent
/// stays in its box.
pub(crate) fn line(theme: Theme, key: String, words: impl Into<String>, role: Colour) -> El {
    text(words.into())
        .key(key)
        .font(bound::label())
        .color(colour(theme, role))
        .wrap_anywhere()
}

/// A small button that sends `op` when pressed, named for what it is about: a list of rows has a distinct name for each button.
pub(crate) fn small<S: 'static>(
    k: &Kit,
    send: &Send<S>,
    key: String,
    words: &str,
    about: &str,
    variant: Variant,
    op: AccessOp,
) -> El {
    let send = Rc::clone(send);
    Button::new("button", words)
        .size(Size::Small)
        .variant(variant)
        .on_press(move |s: &mut S| send(s, Out::Op(op.clone())))
        .build(k)
        .key(key)
        .label(format!("{words} {about}"))
}

/// What a screen draws.
pub(crate) struct Screen<'a> {
    pub which: AccessScreen,
    pub key: &'static str,
    pub title: &'static str,
    /// What the screen is, in a sentence under the title.
    pub words: &'static str,
    pub open: bool,
    pub loaded: bool,
    /// The last read failed (`AgentsState::error` or `ApprovalsState::error`).
    pub failed: bool,
    /// The words for no row, shown for a list that was read and is empty.
    pub empty: &'static str,
    pub rows: Vec<El>,
    pub props: Props<'a>,
}

/// The dialog of a screen, in `layer` while the app layer says it is open.
pub(crate) fn dialog<S: 'static>(s: Screen<'_>, k: &Kit, send: &Send<S>, layer: &mut Vec<El>) {
    let theme = s.props.theme;
    // The status region is always in the tree and the line is put into it: a region that appears together with its text is not announced.
    let mut status = col().key(keys::MESSAGE).role("status").w_full();
    if let Some(m) = &s.props.ui.message {
        status = status.child(
            row()
                .key("access-message-line")
                .w_full()
                .px(space::S3)
                .py(space::S2)
                .radius(radius::MD)
                .fill(colour(theme, Colour::DangerBg))
                .child(line(
                    theme,
                    "access-message-text".to_owned(),
                    m.clone(),
                    Colour::DangerText,
                )),
        );
    }
    let mut body = col()
        .key("access-body")
        .w_full()
        .gap(space::S3)
        .padding(space::S4);
    body = body.child(status);
    if s.failed {
        body = body.child(line(
            theme,
            "list-failed".to_owned(),
            crate::words::LOAD_FAILED,
            Colour::DangerText,
        ));
    }
    if s.loaded && !s.failed && s.rows.is_empty() {
        body = body.child(line(
            theme,
            "list-empty".to_owned(),
            s.empty,
            Colour::TextMuted,
        ));
    }
    if !s.rows.is_empty() {
        body = body.child(
            col()
                .key("access-rows")
                .w_full()
                .gap(space::S2)
                .max_h(LIST_HEIGHT)
                .scroll(ScrollSpec::default())
                .children(s.rows),
        );
    }
    let which = s.which;
    let send = Rc::clone(send);
    Dialog::new(s.key, s.title)
        .description(s.words)
        .width(WIDTH)
        .child(body)
        .open(s.open)
        .on_close(move |st: &mut S| send(st, Out::Op(AccessOp::Hide { screen: which })))
        .build(k, layer);
}
