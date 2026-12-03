//! The Activity tab of the right card in the editor root (E8.3.6, E8.3.3), through Rune's headless runtime and the real app layer: the
//! tab opens by a press on its name and asks the app layer for the newest batches, a batch of another actor shows in its lane and in the
//! count on the tab, a Revert and a Restore ask their question with the focus on Cancel and the question stays when the card folds and
//! goes when the tab changes, the status line says what the app layer refused while the panel is on screen, and the lanes and the zone
//! of the times are the shell's view state. The crate's own rules are `activity-ui-rune`'s tests. Headless on Linux: no macOS window, no
//! GPU, no screen reader and no real clock.

use activity_ui_rune::keys::{batch as bk, checkpoint as ck, lane as lk};
use meldframe_app::{Action, ActivityOp, Confirm, Overlay, Panel, RightTab};
use rune::{ElementInfo, Key, KeyEvent, Mods, PhysicalKeyCode};
use serde_json::json;

#[allow(dead_code)]
mod common;
use common::design::*;

const CLAUDE: &str = "agent:claude";

fn tab(rt: &mut Rt, tab: RightTab) {
    act(
        rt,
        vec![Action::Activity {
            op: ActivityOp::SetTab { tab },
        }],
    );
}

fn asked(rt: &Rt, name: &str) -> usize {
    rt.state
        .outbox()
        .iter()
        .filter(|e| is_effect(e, name))
        .count()
}

/// The Activity tab with a batch of the agent that the page has the ops of (so it can be reverted) and one checkpoint.
fn busy() -> Rt {
    busy_on(&[])
}

/// [`busy`] with these nodes selected.
fn busy_on(select: &[&str]) -> Rt {
    let mut rt = window(select);
    open_activity(&mut rt);
    act(
        &mut rt,
        vec![
            remote_add(1, CLAUDE, "b1", "n1", "Hero"),
            batch_frame(header(1, CLAUDE, "b1", Some("Added a hero.")), 1),
            checkpoints(&["Before the hero"], true),
        ],
    );
    rt
}

#[test]
fn the_tab_opens_by_a_press_on_its_name_and_asks_the_app_layer_for_the_newest_batches() {
    let mut rt = window(&["r1"]);
    assert!(element(&rt, "activity").is_none() && element(&rt, "design-panel").is_some());
    // The list the connection asked for has arrived: opening the tab asks again, for the newest.
    act(
        &mut rt,
        vec![batches(Vec::new(), 0, true), checkpoints(&[], true)],
    );
    let (batches_before, checkpoints_before) =
        (asked(&rt, "FetchBatches"), asked(&rt, "FetchCheckpoints"));
    open_activity(&mut rt);
    assert_eq!(rt.state.app().state().right_tab, RightTab::Activity);
    let card = must(&rt, "right-card");
    assert!(
        inside(&must(&rt, "activity"), &card),
        "the panel is in the card"
    );
    assert!(
        element(&rt, "design-body").is_none(),
        "the Design side is not drawn"
    );
    assert!(
        element(&rt, "properties").is_none(),
        "the Design body is not built"
    );
    assert_eq!(card.rect[2], 360.0, "the card is the wider one");
    assert_eq!(
        asked(&rt, "FetchBatches"),
        batches_before + 1,
        "the app layer asks for the batches"
    );
    assert_eq!(asked(&rt, "FetchCheckpoints"), checkpoints_before + 1);
    click(&mut rt, "tab-design");
    assert!(element(&rt, "activity").is_none() && element(&rt, "properties").is_some());
    assert_eq!(must(&rt, "right-card").rect[2], 288.0);
}

#[test]
fn a_batch_of_another_actor_shows_in_its_lane_and_the_count_is_on_the_tab() {
    let mut rt = window(&[]);
    // Not told yet: the tab says the count is unknown and the panel says so, never a zero.
    let tab_name = |rt: &Rt| must(rt, "tab-activity").label;
    assert_eq!(
        tab_name(&rt).as_deref(),
        Some("Activity batches to review: unknown")
    );
    open_activity(&mut rt);
    assert!(
        must(&rt, "review-count")
            .text
            .unwrap()
            .starts_with("Batches to review: Unknown")
    );
    act(
        &mut rt,
        vec![batches(
            vec![header(1, CLAUDE, "b1", Some("Moved the hero."))],
            1,
            true,
        )],
    );
    assert_eq!(tab_name(&rt).as_deref(), Some("Activity 1 batch to review"));
    assert_eq!(
        must(&rt, "review-count").text.as_deref(),
        Some("1 batch to review")
    );
    assert_eq!(
        must(&rt, &lk("lane-name", CLAUDE)).text.as_deref(),
        Some("claude")
    );
    assert_eq!(
        must(&rt, &bk("note-text", CLAUDE, "b1")).text.as_deref(),
        Some("\u{201c}Moved the hero.\u{201d}"),
        "the first lane is open and its batch is drawn"
    );
    assert!(
        element(&rt, &bk("review-accepted", CLAUDE, "b1")).is_some(),
        "this person may review"
    );
    // The panel is on the tab only: the Design side does not show it and the count stays on the tab.
    tab(&mut rt, RightTab::Design);
    assert!(element(&rt, "activity").is_none());
    assert_eq!(tab_name(&rt).as_deref(), Some("Activity 1 batch to review"));
}

#[test]
fn a_press_on_a_lane_opens_it_and_a_review_button_asks_the_app_layer() {
    let mut rt = window(&[]);
    open_activity(&mut rt);
    act(
        &mut rt,
        vec![batches(
            vec![
                header(2, "agent:cursor", "c1", None),
                header(1, CLAUDE, "b1", None),
            ],
            2,
            true,
        )],
    );
    let (first, second) = (
        rt.state.app().state().activity.lanes[0].actor.clone(),
        rt.state.app().state().activity.lanes[1].actor.clone(),
    );
    assert!(
        element(&rt, &lk("lane-body", &first)).is_some(),
        "the first lane is open"
    );
    assert!(
        element(&rt, &lk("lane-body", &second)).is_none(),
        "the others are folded"
    );
    click(&mut rt, &lk("lane-head", &second));
    assert!(
        element(&rt, &lk("lane-body", &second)).is_some(),
        "a press opens it"
    );
    click(&mut rt, &lk("lane-head", &first));
    assert!(
        element(&rt, &lk("lane-body", &first)).is_none(),
        "and folds the first"
    );
    let before = asked(&rt, "PutBatchReview");
    let actor = &second;
    let prefix = if actor == CLAUDE { "b1" } else { "c1" };
    click(&mut rt, &bk("review-accepted", actor, prefix));
    assert_eq!(asked(&rt, "PutBatchReview"), before + 1);
}

#[test]
fn revert_asks_its_question_with_the_focus_on_cancel_and_cancel_gives_the_focus_back() {
    let mut rt = busy();
    let revert = bk("revert", CLAUDE, "b1");
    assert!(element(&rt, "question-dialog").is_none());
    click(&mut rt, &revert);
    assert!(matches!(
        rt.state.app().state().confirm,
        Some(Confirm::Revert { .. })
    ));
    assert!(element(&rt, "question-dialog").is_some());
    assert_eq!(focused(&rt).as_deref(), Some("question-cancel"));
    press(&mut rt, Key::Escape);
    assert!(
        rt.state.app().state().confirm.is_none(),
        "Escape cancelled it in the app layer"
    );
    assert!(element(&rt, "question-dialog").is_none());
    assert_eq!(
        focused(&rt).as_deref(),
        Some(revert.as_str()),
        "the focus is back on Revert"
    );
    // Confirmed, it is the app layer that acts: the question closes and nothing is left asked.
    click(&mut rt, &revert);
    let before = rt.state.outbox().len();
    click(&mut rt, "question-yes");
    assert!(rt.state.app().state().confirm.is_none());
    assert!(
        rt.state.outbox().len() > before,
        "the app layer handed the transport the revert"
    );
}

#[test]
fn restore_goes_through_the_question_and_create_checkpoint_asks_the_transport() {
    let mut rt = busy();
    let id = rt.state.app().state().checkpoints[0].id.clone();
    assert_eq!(
        must(&rt, &ck("checkpoint-name", &id)).text.as_deref(),
        Some("Before the hero")
    );
    click(&mut rt, &ck("restore", &id));
    assert_eq!(
        rt.state.app().state().confirm,
        Some(Confirm::Restore { id })
    );
    assert_eq!(focused(&rt).as_deref(), Some("question-cancel"));
    click(&mut rt, "question-cancel");
    assert!(rt.state.app().state().confirm.is_none());
    let before = asked(&rt, "PostCheckpoint");
    click(&mut rt, "checkpoint-create");
    assert_eq!(asked(&rt, "PostCheckpoint"), before + 1);
}

#[test]
fn the_question_stays_when_the_card_folds_and_goes_when_the_tab_changes() {
    let mut rt = busy();
    click(&mut rt, &bk("revert", CLAUDE, "b1"));
    assert!(element(&rt, "question-dialog").is_some());
    // The question is the app layer's state and holds the plain keys: folding the card must not leave it held and invisible.
    act(
        &mut rt,
        vec![Action::TogglePanel {
            panel: Panel::Properties,
        }],
    );
    assert!(element(&rt, "right-card").is_none(), "the card is folded");
    assert!(rt.state.app().state().confirm.is_some());
    assert!(
        element(&rt, "question-dialog").is_some(),
        "the question is still on screen"
    );
    click(&mut rt, "question-cancel");
    assert!(rt.state.app().state().confirm.is_none() && element(&rt, "question-dialog").is_none());
    // Open again, ask again, and change the tab: the app layer denies the question whose screen is gone.
    act(
        &mut rt,
        vec![Action::TogglePanel {
            panel: Panel::Properties,
        }],
    );
    click(&mut rt, &bk("revert", CLAUDE, "b1"));
    tab(&mut rt, RightTab::Design);
    assert!(rt.state.app().state().confirm.is_none());
    assert!(element(&rt, "question-dialog").is_none());
}

#[test]
fn the_plain_keys_do_nothing_to_the_selection_behind_the_open_question() {
    let mut rt = busy_on(&["row"]);
    click(&mut rt, &bk("revert", CLAUDE, "b1"));
    assert!(rt.state.app().state().confirm.is_some());
    let (nodes, sent) = (rt.state.app().nodes().len(), ops(&rt).len());
    for key in [Key::Delete, Key::Backspace, Key::Right, Key::Down] {
        press(&mut rt, key);
    }
    assert_eq!(rt.state.app().nodes().len(), nodes, "no node was deleted");
    assert_eq!(ops(&rt).len(), sent, "nothing was moved or sent");
    assert!(
        rt.state.app().state().confirm.is_some(),
        "the question is still open"
    );
    assert!(element(&rt, "question-dialog").is_some());
}

/// Control and K, as the window sends it: the key, the physical code and the primary modifier of a PC.
fn ctrl_k(rt: &mut Rt) {
    rt.key_with(
        KeyEvent {
            key: Key::Command('k'),
            mods: Mods {
                cmd: true,
                ctrl: true,
                ..Mods::default()
            },
        },
        PhysicalKeyCode::KeyK,
        None,
    );
    settle(rt);
}

/// A known interaction, pinned and not changed here: the app layer keeps the palette shut only while a dialog is open
/// (`dialog_open`), and the question before a revert (`confirm`) is not one, so Control and K opens the palette over it. Both are
/// the app layer's state, both are drawn, the palette above, and each Escape closes the one on top and hands the focus down.
#[test]
fn control_k_with_the_question_open_puts_the_palette_over_it_and_the_focus_goes_back_down_the_stack()
 {
    let mut rt = busy();
    let revert = bk("revert", CLAUDE, "b1");
    click(&mut rt, &revert);
    ctrl_k(&mut rt);
    let state = rt.state.app().state();
    assert_eq!(state.overlay, Some(Overlay::Palette), "the palette opened");
    assert!(
        matches!(state.confirm, Some(Confirm::Revert { .. })),
        "the question is still the app layer's"
    );
    let keys = all_keys(&rt);
    let at = |n: &str| {
        keys.iter()
            .position(|k| k == n)
            .unwrap_or_else(|| panic!("no {n}"))
    };
    assert!(
        at("palette-scrim") > at("question-dialog"),
        "the palette is drawn above the question"
    );
    assert!(
        inside(&must(&rt, "input"), &must(&rt, "palette")),
        "the focus is in the palette's field"
    );
    // The first Escape closes the palette and the focus goes back to where it was, on the question.
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.app().state().overlay, None);
    assert!(rt.state.app().state().confirm.is_some());
    assert!(element(&rt, "question-dialog").is_some());
    assert_eq!(focused(&rt).as_deref(), Some("question-cancel"));
    // The second closes the question and the focus is back on the Revert that asked it.
    press(&mut rt, Key::Escape);
    assert!(rt.state.app().state().confirm.is_none());
    assert!(element(&rt, "question-dialog").is_none());
    assert_eq!(focused(&rt).as_deref(), Some(revert.as_str()));
}

/// The Design tab's header with `n` batches to review on the Activity tab: the rectangles of the header, the tab list and the tab.
fn design_header_with(n: u32) -> (Rt, ElementInfo, ElementInfo, ElementInfo) {
    let mut rt = window(&[]);
    open_activity(&mut rt);
    act(
        &mut rt,
        vec![batches(vec![header(1, CLAUDE, "b1", None)], n, true)],
    );
    tab(&mut rt, RightTab::Design);
    assert_eq!(must(&rt, "right-card").rect[2], 288.0, "the Design width");
    let rects = (
        must(&rt, "right-header"),
        must(&rt, "right-tabs"),
        must(&rt, "tab-activity"),
    );
    (rt, rects.0, rects.1, rects.2)
}

#[test]
fn a_count_of_up_to_three_digits_keeps_the_tab_list_inside_the_design_header_and_the_tab_its_name()
{
    for n in [9, 99, 999] {
        let (_rt, head, tabs, tab) = design_header_with(n);
        assert!(
            inside(&tabs, &head),
            "{n}: {:?} is not inside {:?}",
            tabs.rect,
            head.rect
        );
        assert!(inside(&tab, &tabs), "{n}: the Activity tab is in its list");
        assert_eq!(
            tab.label.as_deref(),
            Some(format!("Activity {n} batches to review").as_str()),
            "{n}: the name carries the whole number"
        );
    }
}

/// A known gap, pinned: the kit's badge is a number, with no capped form such as `999+`, and capping it here would draw a number that
/// is not the count (or need a wording rule the shell does not own), so from four digits the end of the tab list is pushed out of the
/// 288 point header of the Design side, by 5 points at 9,999 and 47 at the largest `u32` (a file holds up to 20,000 batch headers, so
/// four and five digits can happen). The tab keeps its whole name. The follow-up is a capped badge in the kit.
#[test]
fn from_four_digits_the_count_overflows_the_design_header_and_the_tab_keeps_its_name() {
    for n in [1_000, 9_999, 20_000, u32::MAX] {
        let (_rt, head, tabs, tab) = design_header_with(n);
        assert!(
            !inside(&tabs, &head),
            "{n}: the gap closed: the list is inside {:?}",
            head.rect
        );
        assert_eq!(
            tab.label.as_deref(),
            Some(format!("Activity {n} batches to review").as_str())
        );
    }
}

#[test]
fn the_status_line_says_what_the_app_layer_refused_while_the_panel_shows_and_goes_with_the_tab() {
    let mut rt = window(&[]);
    // A failure that arrives while the Design side is open is not shown when the tab opens later.
    act(
        &mut rt,
        vec![action(
            json!({"type": "batchRequestFailed", "code": "unavailable"}),
        )],
    );
    open_activity(&mut rt);
    assert!(element(&rt, "message-text").is_none());
    let words = "The server could not be reached. Try again in a moment.";
    act(
        &mut rt,
        vec![action(
            json!({"type": "batchRequestFailed", "code": "unavailable"}),
        )],
    );
    assert_eq!(must(&rt, "message-text").text.as_deref(), Some(words));
    assert_eq!(
        must(&rt, "activity-message").role,
        "status",
        "a live region"
    );
    tab(&mut rt, RightTab::Design);
    tab(&mut rt, RightTab::Activity);
    assert!(
        element(&rt, "message-text").is_none(),
        "the line went with the tab"
    );
}

#[test]
fn the_times_are_written_in_the_zone_the_host_sets_and_in_utc_until_it_does() {
    let mut rt = window(&[]);
    open_activity(&mut rt);
    act(
        &mut rt,
        vec![batches(vec![header(1, CLAUDE, "b1", None)], 1, false)],
    );
    let clock = bk("clock", CLAUDE, "b1");
    // 1,700,000,000 seconds is 22:13:20 UTC on 14 November 2023.
    assert_eq!(must(&rt, &clock).text.as_deref(), Some("22:13:20"));
    rt.update(|s, _| s.set_utc_offset_min(60));
    settle(&mut rt);
    assert_eq!(must(&rt, &clock).text.as_deref(), Some("23:13:20"));
}

#[test]
fn the_activity_tab_and_its_question_are_goldens_that_are_stable_across_two_runs() {
    golden_subtree("design_activity_tab.json", "right-card", busy);
    golden_subtree("design_activity_question.json", "question-dialog", || {
        let mut rt = busy();
        click(&mut rt, &bk("revert", CLAUDE, "b1"));
        rt
    });
}
