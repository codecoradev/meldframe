//! The Approvals screen over the real app layer: the rows (oldest first, only the ones not past their time), the two answers and no
//! third, what a press asks of the app layer, a row that goes when its time comes, the words of a refusal and the keyboard.

mod common;

use access_ui_rune::keys::{self, approval as ak};
use common::*;
use meldframe_app::{AccessRequest, AccessScreen, ApprovalDecision};
use meldframe_ui_rune::bound::Theme;
use rune::Key;

fn two() -> Vec<serde_json::Value> {
    vec![
        approval(1, "agent:claude", "file_dev", T - 2 * MIN, T + 10 * MIN),
        approval(2, "agent:helper", "file_dev", T - MIN, T + 5 * MIN),
    ]
}

fn open() -> Rt {
    let mut rt = window(Theme::Dark);
    approvals_with(&mut rt, two());
    rest(&mut rt);
    rt
}

fn has(rt: &Rt, key: String) -> bool {
    element(rt, &key).is_some()
}

#[test]
fn a_row_says_who_where_what_and_when_and_offers_two_answers() {
    let rt = open();
    assert!(element(&rt, "approvals-dialog").is_some());
    let who = text(&rt, &ak("who", &aid(1))).expect("who");
    assert!(who.contains("file_dev"), "{who}");
    assert!(
        text(&rt, &ak("what", &aid(1))).as_deref() == Some("Delete n1"),
        "the kind is said in words: {:?}",
        text(&rt, &ak("what", &aid(1)))
    );
    let times = text(&rt, &ak("times", &aid(1))).expect("times");
    assert!(
        times.starts_with("Asked ") && times.contains("runs out"),
        "{times}"
    );
    assert_eq!(words_under(&rt, &ak("approve", &aid(1))), ["Approve once"]);
    assert_eq!(words_under(&rt, &ak("deny", &aid(1))), ["Deny"]);
    assert!(
        !has(&rt, ak("always", &aid(1))) && !has(&rt, ak("approve-always", &aid(1))),
        "there is no third answer"
    );
}

#[test]
fn the_rows_are_the_oldest_first() {
    let rt = open();
    let (a, b) = (
        rect(&rt, &ak("approval", &aid(1))),
        rect(&rt, &ak("approval", &aid(2))),
    );
    assert!(a[1] < b[1], "the older request is above");
}

#[test]
fn a_press_asks_the_app_to_decide_and_nothing_else() {
    let mut rt = open();
    press(&mut rt, &ak("approve", &aid(1)));
    assert_eq!(
        rt.state.requests.last(),
        Some(&AccessRequest::Decide {
            id: aid(1),
            decision: ApprovalDecision::Approve
        })
    );
    press(&mut rt, &ak("deny", &aid(2)));
    assert_eq!(
        rt.state.requests.last(),
        Some(&AccessRequest::Decide {
            id: aid(2),
            decision: ApprovalDecision::Deny
        })
    );
}

#[test]
fn a_row_has_no_buttons_while_its_answer_is_out_and_goes_when_it_is_answered() {
    let mut rt = open();
    press(&mut rt, &ak("approve", &aid(1)));
    assert!(!has(&rt, ak("approve", &aid(1))) && !has(&rt, ak("deny", &aid(1))));
    assert!(
        has(&rt, ak("approve", &aid(2))),
        "the other row keeps its buttons"
    );
    approval_done(&mut rt, 1, ApprovalDecision::Approve, 200, None);
    rest(&mut rt);
    assert!(
        !has(&rt, ak("approval", &aid(1))),
        "an answered approval is gone"
    );
    assert!(has(&rt, ak("approval", &aid(2))));
}

#[test]
fn a_row_goes_at_its_time() {
    let mut rt = open();
    tick(&mut rt, T + 6 * MIN);
    assert!(!has(&rt, ak("approval", &aid(2))), "past its time");
    assert!(has(&rt, ak("approval", &aid(1))));
}

#[test]
fn a_refusal_is_said_in_the_screens_words() {
    let mut rt = open();
    press(&mut rt, &ak("approve", &aid(1)));
    approval_done(
        &mut rt,
        1,
        ApprovalDecision::Approve,
        409,
        Some("approval_not_pending"),
    );
    let said = text(&rt, "access-message-text").expect("the message");
    assert_eq!(said, access_ui_rune::refusal_words("approval_not_pending"));
    assert!(
        !said.contains("approval_not_pending"),
        "the code is never shown"
    );
}

#[test]
fn nothing_waiting_is_said_once_the_list_was_read() {
    let mut rt = window(Theme::Dark);
    approvals_with(&mut rt, Vec::new());
    rest(&mut rt);
    assert!(
        words_under(&rt, "approvals-dialog")
            .iter()
            .any(|t| t == "Nothing is waiting for you.")
            || text(&rt, "list-empty").as_deref() == Some("Nothing is waiting for you.")
    );
}

#[test]
fn escape_closes_it_and_the_focus_goes_back_to_the_button() {
    let mut rt = window(Theme::Dark);
    sign_in(&mut rt);
    tab_to(&mut rt, keys::OPEN_APPROVALS);
    key(&mut rt, Key::Text(" ".into()));
    rest(&mut rt);
    assert!(rt.state.app.state().access.approvals.open);
    key(&mut rt, Key::Escape);
    rest(&mut rt);
    assert!(!rt.state.app.state().access.approvals.open);
    assert_eq!(focused(&rt).as_deref(), Some(keys::OPEN_APPROVALS));
    let _ = AccessScreen::Approvals;
}
