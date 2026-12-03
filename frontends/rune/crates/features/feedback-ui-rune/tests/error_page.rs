//! The error page: the words for each failure, what it draws, and that what the server or the platform said is made safe here and
//! shown as plain text. There is no app layer behind this page, so the text is cleaned in this crate, once. Also its roles, its key,
//! its goldens, its glossary scan and the hostile text scenario.

mod common;

use common::live::*;
use common::*;
use feedback_ui_rune::{ErrorPage, Failure, FailureKind, Out, keys, page_for};
use meldframe_ui_rune::bound::Theme;
use meldframe_ui_rune::gallery::glossary::assert_none_avoided;
use meldframe_ui_rune::gallery::words::visible_words;

const HIDDEN: [char; 7] = [
    '\u{202e}', '\u{200b}', '\u{2800}', '\u{feff}', '\u{3164}', '\u{2066}', '\u{0007}',
];

fn clean(texts: Vec<String>) {
    for text in texts {
        assert!(!text.contains(HIDDEN), "a hidden character in {text:?}");
    }
}

fn load(status: u16, body: &str) -> Failure {
    Failure::Load {
        status,
        body: body.into(),
    }
}

fn detail(p: &ErrorPage) -> Option<&str> {
    p.detail.as_deref()
}

#[test]
fn a_refusal_of_the_load_says_what_the_server_answered_and_what_to_do() {
    let p = page_for(&load(403, "no"), false);
    assert_eq!(
        (p.kind, p.title),
        (FailureKind::NoAccess, "No access to this file")
    );
    assert_eq!(detail(&p), Some("The server answered 403: no"));
    let p = page_for(&load(401, "unauthenticated"), false);
    assert_eq!(p.kind, FailureKind::NotAccepted);
    assert_eq!(detail(&p), Some("The server answered 401: unauthenticated"));
    let dev = page_for(&load(401, ""), true);
    assert_eq!(
        detail(&dev),
        Some(
            "The server answered 401. The dev credential is missing or wrong: run `just dev` first, then open the app again."
        )
    );
    let p = page_for(&load(500, "boom"), false);
    assert_eq!(
        (p.kind, detail(&p)),
        (FailureKind::Server, Some("The server answered 500: boom"))
    );
    for p in [
        page_for(&load(403, ""), false),
        page_for(&load(0, ""), false),
        p,
    ] {
        assert_eq!(p.action, "Try again");
        assert!(
            p.text.to_lowercase().contains("nothing was changed"),
            "{}",
            p.text
        );
    }
}

#[test]
fn no_answer_at_all_is_cannot_reach_the_server_with_no_detail() {
    let p = page_for(&load(0, "ignored"), false);
    assert_eq!(
        (p.kind, p.title, p.detail),
        (FailureKind::Unreachable, "Can't reach the server", None)
    );
}

#[test]
fn a_start_that_failed_says_what_the_platform_said_when_it_said_something() {
    let p = page_for(
        &Failure::Start {
            message: "no GPU adapter was found".into(),
        },
        false,
    );
    assert_eq!(
        (p.kind, p.title),
        (FailureKind::Start, "The editor could not start")
    );
    assert_eq!(detail(&p), Some("no GPU adapter was found"));
    assert_eq!(
        page_for(
            &Failure::Start {
                message: " \u{200b}\u{202e} ".into()
            },
            false
        )
        .detail,
        None
    );
}

#[test]
fn the_page_draws_the_title_the_words_the_detail_and_the_one_button() {
    let mut rt = error_window(Theme::Dark, page_for(&load(503, "try later"), false));
    assert_eq!(
        text(&rt, keys::ERROR_TITLE).as_deref(),
        Some("The server could not open the file")
    );
    assert_eq!(
        text(&rt, "error-text").as_deref(),
        Some("Nothing was changed. Try again in a moment.")
    );
    assert_eq!(
        text(&rt, "detail-text").as_deref(),
        Some("The server answered 503: try later")
    );
    assert_eq!(node(&rt, keys::ERROR_PAGE)["role"], "main");
    assert_eq!(node(&rt, "error-alert")["role"], "alert");
    let title = node(&rt, keys::ERROR_TITLE);
    assert_eq!(
        (title["role"].clone(), title["level"].clone()),
        ("heading".into(), 1.into())
    );
    press(&mut rt, keys::ERROR_AGAIN);
    assert_eq!(rt.state.sent, [Out::TryAgain]);
}

#[test]
fn a_page_with_no_detail_has_no_detail_box() {
    let rt = error_window(Theme::Light, page_for(&load(0, ""), false));
    assert!(element(&rt, keys::ERROR_DETAIL).is_none());
    assert_eq!(
        rt.elements().iter().filter(|e| e.role == "button").count(),
        1
    );
}

#[test]
fn the_page_is_the_whole_window_and_the_card_is_centred() {
    let rt = error_window(Theme::Dark, page_for(&load(403, "x"), false));
    assert_eq!(rect(&rt, keys::ERROR_PAGE), [0.0, 0.0, SIZE.0, SIZE.1]);
    let [x, _, w, _] = rect(&rt, "error-card");
    assert_eq!(x + w / 2.0, SIZE.0 / 2.0);
    assert!(w <= 14.0 * 32.0, "the `max-w-md` of the web copy: {w}");
}

#[test]
fn each_kind_of_failure_in_both_themes_is_its_golden_and_the_same_bytes_twice() {
    for _ in 0..2 {
        for theme in Theme::ALL {
            for (name, rt) in page_states(theme) {
                golden(&name, &rt);
            }
        }
    }
}

#[test]
fn no_text_of_any_page_with_a_golden_is_a_term_the_glossary_avoids() {
    for (name, rt) in page_states(Theme::Dark) {
        let words = visible_words(&rt);
        assert!(!words.is_empty(), "{name} drew no words");
        assert_none_avoided(words.iter().map(String::as_str), &[]);
    }
}

#[test]
fn no_word_of_an_error_page_for_any_kind_of_failure_is_a_term_the_glossary_avoids() {
    let mut all: Vec<String> = Vec::new();
    for dev in [false, true] {
        for status in [0u16, 401, 403, 404, 500, 503] {
            let p = page_for(
                &Failure::Load {
                    status,
                    body: "text".into(),
                },
                dev,
            );
            all.extend([p.title.to_owned(), p.text.to_owned(), p.action.to_owned()]);
            all.extend(p.detail);
        }
    }
    let p = page_for(
        &Failure::Start {
            message: "no adapter".into(),
        },
        false,
    );
    all.extend([p.title.to_owned(), p.text.to_owned(), p.action.to_owned()]);
    assert_none_avoided(all.iter().map(String::as_str), &[]);
}

#[test]
fn the_error_page_is_the_main_landmark_with_an_alert_a_heading_and_one_button() {
    let rt = error_window(
        Theme::Light,
        page_for(
            &Failure::Load {
                status: 403,
                body: String::new(),
            },
            false,
        ),
    );
    assert_eq!(element(&rt, keys::ERROR_PAGE).expect("page").role, "main");
    assert_eq!(element(&rt, "error-alert").expect("alert").role, "alert");
    assert_eq!(
        element(&rt, keys::ERROR_TITLE).expect("title").role,
        "heading"
    );
    let b = element(&rt, keys::ERROR_AGAIN).expect("button");
    assert_eq!((b.role, b.label.as_deref()), ("button", Some("Try again")));
    assert!(b.rect[2] >= 24.0 && b.rect[3] >= 24.0);
}

#[test]
fn the_error_page_button_takes_the_focus_by_tab_and_asks_the_host_to_try_again() {
    let mut rt = error_window(
        Theme::Dark,
        page_for(
            &Failure::Load {
                status: 0,
                body: String::new(),
            },
            false,
        ),
    );
    tab_to(&mut rt, keys::ERROR_AGAIN);
    key(&mut rt, rune::Key::Enter);
    assert_eq!(rt.state.sent, [feedback_ui_rune::Out::TryAgain]);
}

#[test]
fn a_body_of_the_server_is_shown_clean_on_one_line_and_cut_to_200_characters() {
    let body = format!("\u{202e}denied\u{200b}\u{0007} {}", "b".repeat(5000));
    let page = page_for(&Failure::Load { status: 403, body }, false);
    let expected = format!("The server answered 403: denied {}", "b".repeat(193));
    assert_eq!(detail(&page), Some(expected.as_str()));
    let rt = error_window(Theme::Dark, page);
    clean(all_text(&rt));
    assert_eq!(text(&rt, "detail-text").as_deref(), Some(expected.as_str()));
}

#[test]
fn a_start_message_is_shown_clean_on_one_line_and_cut_to_500_characters() {
    let message = format!(
        "\u{2800}\u{3164}no \u{202e}GPU\u{200b}\nfound {}",
        "m".repeat(2000)
    );
    let page = page_for(&Failure::Start { message }, true);
    let cleaned = format!("no GPU found {}", "m".repeat(2000));
    let expected: String = cleaned.chars().take(500).collect();
    assert_eq!(detail(&page), Some(expected.as_str()));
    let rt = error_window(Theme::Light, page);
    clean(all_text(&rt));
    assert_eq!(text(&rt, "detail-text").as_deref(), Some(expected.as_str()));
}

#[test]
fn a_long_unbroken_message_stays_inside_the_card_and_its_detail_box() {
    let message = "m".repeat(1000);
    let rt = error_window(Theme::Dark, page_for(&Failure::Start { message }, false));
    let inside = |inner: [f32; 4], outer: [f32; 4]| {
        inner[0] >= outer[0] - 0.5 && inner[0] + inner[2] <= outer[0] + outer[2] + 0.5
    };
    let (card, detail, shown) = (
        rect(&rt, "error-card"),
        rect(&rt, keys::ERROR_DETAIL),
        rect(&rt, "detail-text"),
    );
    assert!(inside(detail, card), "detail {detail:?} card {card:?}");
    assert!(inside(shown, detail), "text {shown:?} detail {detail:?}");
    assert!(shown[3] > 3.0 * 16.0, "it wrapped onto several lines");
}

#[test]
fn the_title_key_of_the_host_names_the_title() {
    let rt = error_window(Theme::Dark, page_for(&load(0, ""), false));
    let title = element(&rt, feedback_ui_rune::ERROR_TITLE_KEY).expect("the title");
    assert_eq!(title.role, "heading");
}
