//! The hostile text scenario (U9) for the banners and the toast: a refusal message, a code and a canvas error that hold U+202E, U+200B and
//! the other hidden characters, a line break, a very long run and a control character. The text of the app layer is made safe where it
//! enters it; the reason a canvas could not start has no app layer behind it and is made safe here, once, by `meldframe_text::label`,
//! and this asks the tree for the words that are drawn, and for where they are.

mod common;

use common::live::*;
use common::*;
use meldframe_app::{Action, Frame};
use meldframe_ui_rune::bound::Theme;

const HIDDEN: [char; 7] = [
    '\u{202e}', '\u{200b}', '\u{2800}', '\u{feff}', '\u{3164}', '\u{2066}', '\u{0007}',
];

fn clean(texts: Vec<String>) {
    for text in texts {
        assert!(!text.contains(HIDDEN), "a hidden character in {text:?}");
    }
}

#[test]
fn a_canvas_error_with_hidden_characters_a_line_break_and_a_long_run_is_shown_clean_one_line_and_cut()
 {
    let mut rt = live(Theme::Dark, with_frame());
    let raw = format!(
        "no \u{202e}GPU\u{200b} adapter\u{0007}\nsecond line {}",
        "x".repeat(3000)
    );
    update(&mut rt, |s| s.canvas_error = Some(raw));
    let cleaned = format!("no GPU adapter second line {}", "x".repeat(3000));
    let detail: String = cleaned.chars().take(500).collect();
    let words = text(&rt, "text").expect("the banner's text");
    assert_eq!(words, format!("The canvas could not start: {detail}"));
    clean(all_text(&rt));
    let (banner, shown) = (rect(&rt, "banner-canvas-error"), rect(&rt, "text"));
    assert!(
        shown[0] >= banner[0] - 0.5 && shown[0] + shown[2] <= banner[0] + banner[2] + 0.5,
        "text {shown:?} banner {banner:?}"
    );
}

#[test]
fn a_refusal_message_of_the_server_reaches_the_banner_clean_and_on_one_line() {
    let rt = window(
        Theme::Light,
        refused(
            with_frame(),
            "client_kind_refused",
            "this \u{202e}server\u{200b}\naccepts: web",
        ),
    );
    clean(all_text(&rt));
    let words = text(&rt, "text").expect("the banner's text");
    assert!(
        words.ends_with("The server said: this server accepts: web"),
        "{words}"
    );
}

#[test]
fn a_toast_of_a_hostile_code_is_made_from_the_code_the_app_layer_made_safe() {
    let mut rt = live(Theme::Dark, with_frame());
    let key = sent_key(&mut rt);
    tell(
        &mut rt,
        Action::Frame {
            now_ms: 2,
            frame: Frame::Rejected {
                key,
                code: "\u{202e}evil\u{200b}".into(),
                retryable: false,
            },
        },
    );
    assert!(rt.state.toast.current().is_some(), "said");
    clean(all_text(&rt));
}
