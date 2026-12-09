//! The Connected agents screen over the real app layer: the rows by state with the buttons each state allows, the three tier lines and the
//! cap picked on them (Read always in), what each press asks of the app layer, no buttons while an answer is out, the words of a
//! refusal and of a failed list, and the keyboard of the dialog (Tab stays inside, Escape closes, the focus goes back).

mod common;

use access_ui_rune::keys::{self, grant as gk};
use common::*;
use meldframe_app::{AccessRequest, AccessScreen, GrantAction, Tier};
use meldframe_ui_rune::bound::Theme;
use rune::Key;

fn three() -> Vec<serde_json::Value> {
    vec![
        grant(1, "Claude", "pending", &["read"], T),
        grant(2, "Helper", "active", &["read", "change"], T - MIN),
        ended(
            grant(3, "Zed", "revoked", &["read"], T - 2 * MIN),
            "revoked",
            "failed",
            T - MIN,
        ),
    ]
}

fn open() -> Rt {
    let mut rt = window(Theme::Dark);
    agents_with(&mut rt, three());
    rest(&mut rt);
    rt
}

fn has(rt: &Rt, key: String) -> bool {
    element(rt, &key).is_some()
}

#[test]
fn the_screen_is_a_dialog_with_its_title_and_words() {
    let rt = open();
    let all = all_text(&rt);
    assert!(all.iter().any(|t| t == "Connected agents"));
    assert!(
        all.iter()
            .any(|t| t.starts_with("An agent asks before it works in your designs."))
    );
    assert!(element(&rt, "agents-dialog").is_some());
}

fn all_text<S>(rt: &rune::Runtime<S>) -> Vec<String> {
    rt.elements()
        .into_iter()
        .flat_map(|e| [e.text, e.label, e.description])
        .flatten()
        .collect()
}

#[test]
fn a_row_has_the_state_the_label_the_times_and_the_buttons_its_state_allows() {
    let rt = open();
    let id = |n| gid(n);
    // Pending: Approve and Deny.
    assert_eq!(
        text(&rt, &gk("state", &id(1))).as_deref(),
        Some("Waiting for you")
    );
    assert!(has(&rt, gk("approve", &id(1))) && has(&rt, gk("deny", &id(1))));
    assert!(!has(&rt, gk("revoke", &id(1))));
    // Active: Revoke.
    assert_eq!(text(&rt, &gk("state", &id(2))).as_deref(), Some("Allowed"));
    assert!(has(&rt, gk("revoke", &id(2))));
    assert!(!has(&rt, gk("approve", &id(2))) && !has(&rt, gk("allow-again", &id(2))));
    // Ended, the provider could not be told: Allow again and Retry.
    assert_eq!(
        text(&rt, &gk("state", &id(3))).as_deref(),
        Some("Revoked. The sign-in provider could not be told; try again.")
    );
    assert!(has(&rt, gk("allow-again", &id(3))) && has(&rt, gk("retry-revoke", &id(3))));
    assert_eq!(text(&rt, &gk("label", &id(1))).as_deref(), Some("Claude"));
    let times = text(&rt, &gk("times", &id(3))).expect("times");
    assert!(times.starts_with("Asked 2023-11-14 22:11 UTC"), "{times}");
    assert!(times.contains("Ended 2023-11-14 22:12 UTC"), "{times}");
}

#[test]
fn the_rows_come_in_the_order_the_app_layer_gives_them_pending_active_ended() {
    let rt = open();
    let y = |n| rect(&rt, &gk("grant", &gid(n)))[1];
    assert!(y(1) < y(2) && y(2) < y(3), "{} {} {}", y(1), y(2), y(3));
}

#[test]
fn the_tier_lines_are_the_app_layers_words_with_read_always_in_and_locked() {
    let rt = open();
    let line = |n, tier: &str| element(&rt, &gk(&format!("tier-{tier}"), &gid(n))).expect("a line");
    let read = line(1, "read");
    let words = words_under(&rt, &read.key.clone().unwrap());
    assert!(
        words.iter().any(|w| w == "See your designs (Read)"),
        "{words:?}"
    );
    let change = words_under(&rt, &line(1, "change").key.unwrap());
    assert!(
        change
            .iter()
            .any(|w| w.starts_with("Create and change designs")),
        "{change:?}"
    );
    let delete = words_under(&rt, &line(1, "delete").key.unwrap());
    assert!(
        delete
            .iter()
            .any(|w| w.starts_with("Delete frames and large parts")),
        "{delete:?}"
    );
    let access = &rt.state.app.state().access.agents.rows;
    let pending = &access[0];
    assert!(
        pending.lines[0].locked && !pending.lines[1].locked,
        "Read is locked, Change is not, while pending"
    );
    let active = access.iter().find(|r| r.id == gid(2)).unwrap();
    assert!(
        active.lines.iter().all(|l| l.locked),
        "an active grant changes only by ending it"
    );
}

#[test]
fn picking_a_tier_is_the_apps_and_approve_sends_the_cap_picked() {
    let mut rt = open();
    // Read only until the person picks more.
    assert_eq!(
        rt.state.app.state().access.agents.rows[0].chosen,
        [Tier::Read]
    );
    tab_to(&mut rt, &gk("tier-delete", &gid(1)));
    key(&mut rt, Key::Text(" ".into()));
    assert_eq!(
        rt.state.app.state().access.agents.rows[0].chosen,
        [Tier::Read, Tier::Delete],
        "the tiers are independent: Delete does not need Change"
    );
    assert!(
        rt.state.requests.last() == Some(&AccessRequest::FetchGrants {}),
        "picking asks nothing of the server"
    );
    press(&mut rt, &gk("approve", &gid(1)));
    assert_eq!(
        rt.state.requests.last(),
        Some(&AccessRequest::Grant {
            id: gid(1),
            action: GrantAction::Approve,
            cap: Some(vec![Tier::Read, Tier::Delete]),
        })
    );
}

#[test]
fn the_other_buttons_each_send_their_one_step() {
    let mut rt = open();
    let sent = |rt: &Rt| rt.state.requests.last().cloned().expect("a request");
    press(&mut rt, &gk("revoke", &gid(2)));
    assert_eq!(
        sent(&rt),
        AccessRequest::Grant {
            id: gid(2),
            action: GrantAction::Revoke,
            cap: None
        }
    );
    press(&mut rt, &gk("retry-revoke", &gid(3)));
    assert_eq!(
        sent(&rt),
        AccessRequest::Grant {
            id: gid(3),
            action: GrantAction::RetryRevoke,
            cap: None
        }
    );
    press(&mut rt, &gk("deny", &gid(1)));
    assert_eq!(
        sent(&rt),
        AccessRequest::Grant {
            id: gid(1),
            action: GrantAction::Deny,
            cap: None
        }
    );
    let mut rt = open();
    // The row is below the list's fold, so it is pressed with the keyboard, which scrolls to it.
    tab_to(&mut rt, &gk("allow-again", &gid(3)));
    key(&mut rt, Key::Text(" ".into()));
    assert_eq!(
        sent(&rt),
        AccessRequest::Grant {
            id: gid(3),
            action: GrantAction::AllowAgain,
            cap: Some(vec![Tier::Read])
        }
    );
}

#[test]
fn a_row_has_no_buttons_and_no_switches_while_its_answer_is_out_and_gets_them_back_after() {
    let mut rt = open();
    press(&mut rt, &gk("approve", &gid(1)));
    for k in ["approve", "deny", "revoke", "allow-again", "retry-revoke"] {
        assert!(!has(&rt, gk(k, &gid(1))), "{k} while the answer is out");
    }
    let sw = element(&rt, &gk("tier-change", &gid(1))).expect("the line stays");
    assert!(
        !sw.focusable,
        "the line cannot be switched while the answer is out"
    );
    // The other rows keep theirs.
    assert!(has(&rt, gk("revoke", &gid(2))));
    grant_done(
        &mut rt,
        1,
        GrantAction::Approve,
        409,
        Some("grant_wrong_state"),
    );
    assert!(
        has(&rt, gk("approve", &gid(1))),
        "the answer came: the buttons are back"
    );
}

#[test]
fn a_refusal_is_said_in_the_screens_words_and_never_in_the_servers() {
    let mut rt = open();
    press(&mut rt, &gk("deny", &gid(1)));
    grant_done(
        &mut rt,
        1,
        GrantAction::Deny,
        409,
        Some("grant_wrong_state"),
    );
    assert_eq!(
        text(&rt, "access-message-text").as_deref(),
        Some("That agent changed since you looked. Nothing was changed.")
    );
    assert_eq!(element(&rt, keys::MESSAGE).expect("region").role, "status");
    // A code it has no words for gets the general sentence; the server's own sentence ("x") is never shown.
    press(&mut rt, &gk("revoke", &gid(2)));
    grant_done(&mut rt, 2, GrantAction::Revoke, 400, Some("some_new_code"));
    assert_eq!(
        text(&rt, "access-message-text").as_deref(),
        Some("That did not work. Nothing was changed. Try again.")
    );
    assert!(!all_text(&rt).iter().any(|t| t == "x"));
    // The next press clears the line.
    press(&mut rt, &gk("revoke", &gid(2)));
    assert!(element(&rt, "access-message-text").is_none());
}

#[test]
fn a_list_that_could_not_be_read_says_so_and_keeps_the_rows() {
    let mut rt = open();
    answer(
        &mut rt,
        meldframe_app::AccessAnswer::Grants {
            status: 503,
            body: "<html>".into(),
        },
    );
    assert_eq!(
        text(&rt, "list-failed").as_deref(),
        Some("The list could not be loaded. It is asked for again every few seconds.")
    );
    assert!(has(&rt, gk("grant", &gid(1))), "the rows stay as they were");
}

#[test]
fn an_empty_list_says_so_once_it_was_read() {
    let mut rt = window(Theme::Dark);
    sign_in(&mut rt);
    show(&mut rt, AccessScreen::Agents);
    assert!(
        element(&rt, "list-empty").is_none(),
        "nothing is said before the list is read"
    );
    grants_answer(&mut rt, vec![]);
    assert_eq!(
        text(&rt, "list-empty").as_deref(),
        Some("No agent has asked to work in your designs yet.")
    );
}

#[test]
fn the_buttons_are_named_for_their_agent_so_a_list_of_rows_has_a_name_for_each() {
    let rt = open();
    let names: Vec<String> = rt
        .accessibility_json()
        .to_string()
        .match_indices("Approve Claude")
        .map(|_| "Approve Claude".to_owned())
        .collect();
    assert!(!names.is_empty(), "the button is named for its agent");
    let json = rt.accessibility_json().to_string();
    assert!(json.contains("Revoke Helper") && json.contains("Allow again Zed"));
}

#[test]
fn tab_stays_inside_the_dialog_escape_closes_it_and_the_focus_goes_back_to_the_opener() {
    let mut rt = window(Theme::Dark);
    sign_in(&mut rt);
    tab_to(&mut rt, keys::OPEN_AGENTS);
    key(&mut rt, Key::Enter);
    grants_answer(&mut rt, three());
    rest(&mut rt);
    let stops = tab_stops(&mut rt);
    assert!(
        stops
            .iter()
            .all(|k| k != keys::OPEN_AGENTS && k != keys::SIGN_OUT),
        "the page under the dialog takes no focus: {stops:?}"
    );
    assert!(stops.contains(&gk("approve", &gid(1))));
    assert!(stops.contains(&gk("revoke", &gid(2))));
    key(&mut rt, Key::Escape);
    rest(&mut rt);
    assert!(
        !rt.state.app.state().access.agents.open,
        "Escape asks the app to hide the screen"
    );
    assert_eq!(
        focused(&rt).as_deref(),
        Some(keys::OPEN_AGENTS),
        "the focus is back on the opener"
    );
}

#[test]
fn a_press_on_the_scrim_closes_the_screen() {
    let mut rt = open();
    rt.pointer_down(2.0, 2.0);
    rt.pointer_up(2.0, 2.0);
    settle(&mut rt);
    assert!(!rt.state.app.state().access.agents.open);
}

#[test]
fn a_signed_out_answer_while_open_takes_the_screen_and_the_bar_away() {
    let mut rt = open();
    signed_out(&mut rt);
    rest(&mut rt);
    assert!(element(&rt, "agents-dialog").is_none());
    assert!(element(&rt, keys::BAR).is_none());
}
