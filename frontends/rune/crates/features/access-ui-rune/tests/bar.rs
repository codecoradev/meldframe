//! The bar: three buttons for a signed-in person and nothing for anybody else, with the counts the app layer holds on them, what each press
//! asks of the app layer, and the Tab order and the names of its buttons.

mod common;

use access_ui_rune::keys;
use common::*;
use meldframe_app::{AccessOp, AccessRequest, AccessScreen, Effect};
use meldframe_ui_rune::bound::Theme;

fn dark() -> Rt {
    window(Theme::Dark)
}

fn bar_words(rt: &Rt) -> Vec<String> {
    [keys::OPEN_APPROVALS, keys::OPEN_AGENTS, keys::SIGN_OUT]
        .iter()
        .flat_map(|k| words_under(rt, k))
        .collect()
}

#[test]
fn nobody_gets_the_bar_until_the_server_says_a_person_is_signed_in() {
    let mut rt = dark();
    assert!(element(&rt, keys::BAR).is_none(), "nobody has asked yet");
    session_down(&mut rt);
    assert!(
        element(&rt, keys::BAR).is_none(),
        "the server could not say"
    );
    signed_out(&mut rt);
    assert!(element(&rt, keys::BAR).is_none(), "signed out");
    sign_in_as(&mut rt, "agent:someone");
    assert!(
        element(&rt, keys::BAR).is_none(),
        "an agent's credential decides nothing"
    );
    sign_in(&mut rt);
    assert!(element(&rt, keys::BAR).is_some(), "a person");
}

#[test]
fn the_bar_has_the_three_buttons_in_the_order_of_the_web_bar() {
    let mut rt = dark();
    sign_in(&mut rt);
    assert_eq!(
        bar_words(&rt),
        ["Approvals", "Connected agents", "Sign out"]
    );
    let stops = tab_stops(&mut rt);
    assert_eq!(
        stops,
        [keys::OPEN_APPROVALS, keys::OPEN_AGENTS, keys::SIGN_OUT]
    );
}

#[test]
fn the_counts_are_the_apps_and_appear_once_it_has_read_the_lists() {
    let mut rt = dark();
    agents_with(
        &mut rt,
        vec![
            grant(1, "Claude", "pending", &["read"], T),
            grant(2, "Helper", "pending", &["read"], T),
            grant(3, "Zed", "active", &["read"], T),
        ],
    );
    assert!(
        bar_words(&rt).contains(&"Connected agents (2 waiting)".to_owned()),
        "{:?}",
        bar_words(&rt)
    );
    op(&mut rt, AccessOp::Tick { now_ms: T });
    show(&mut rt, AccessScreen::Approvals);
    approvals_answer(
        &mut rt,
        vec![
            approval(1, "agent:claude", "file_dev", T, T + LIFE),
            approval(2, "agent:claude", "file_dev", T, T + LIFE),
            approval(3, "agent:claude", "file_dev", T, T - MIN),
        ],
    );
    assert!(
        bar_words(&rt).contains(&"Approvals (2)".to_owned()),
        "an expired one is not counted"
    );
}

#[test]
fn a_press_asks_the_app_to_open_a_screen_or_to_sign_out_and_nothing_else() {
    let mut rt = dark();
    sign_in(&mut rt);
    press(&mut rt, keys::OPEN_AGENTS);
    assert!(rt.state.app.state().access.agents.open);
    assert_eq!(rt.state.requests, [AccessRequest::FetchGrants {}]);
    // The modal screen is on top: close it, then the other one.
    key(&mut rt, rune::Key::Escape);
    rest(&mut rt);
    assert!(
        !rt.state.app.state().access.agents.open,
        "Escape closes the screen"
    );
    press(&mut rt, keys::OPEN_APPROVALS);
    assert!(rt.state.app.state().access.approvals.open);
    assert_eq!(
        rt.state.requests.last(),
        Some(&AccessRequest::FetchApprovals {})
    );
    key(&mut rt, rune::Key::Escape);
    rest(&mut rt);
    press(&mut rt, keys::SIGN_OUT);
    assert_eq!(
        rt.state.requests.last(),
        Some(&AccessRequest::SignOut { all: false }),
        "Sign out ends this sign-in only"
    );
    assert!(
        rt.state
            .effects
            .iter()
            .all(|e| matches!(e, Effect::Access { .. })),
        "no effect of another kind"
    );
}

#[test]
fn the_answer_to_sign_out_takes_the_bar_away() {
    let mut rt = dark();
    sign_in(&mut rt);
    press(&mut rt, keys::SIGN_OUT);
    answer(
        &mut rt,
        meldframe_app::AccessAnswer::SignOut {
            status: 204,
            body: String::new(),
        },
    );
    assert!(element(&rt, keys::BAR).is_none());
}

#[test]
fn space_and_return_press_a_focused_button() {
    let mut rt = dark();
    sign_in(&mut rt);
    tab_to(&mut rt, keys::OPEN_AGENTS);
    key(&mut rt, rune::Key::Enter);
    assert!(rt.state.app.state().access.agents.open, "Return presses");
    key(&mut rt, rune::Key::Escape);
    rest(&mut rt);
    tab_to(&mut rt, keys::OPEN_APPROVALS);
    key(&mut rt, rune::Key::Text(" ".into()));
    assert!(rt.state.app.state().access.approvals.open, "Space presses");
}
