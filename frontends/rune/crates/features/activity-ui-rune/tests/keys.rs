//! The keys of the panel's elements are made from what a part is, and two parts that are not the same part never share one, while two
//! rows that are the same part (a lane that lists a prefix twice) still draw as two elements.

mod common;

use activity_ui_rune::keys;
use common::*;
use meldframe_ui_rune::bound::Theme;

#[test]
fn an_actor_with_a_dot_is_not_mistaken_for_another_actor_with_another_prefix() {
    // Without the length of the actor, `a.b` with prefix `c` and `a` with prefix `b.c` would both be `a.b.c`.
    assert_ne!(
        keys::batch("revert", "agent:a.b", "c"),
        keys::batch("revert", "agent:a", "b.c")
    );
    // The kind never holds an `@`, so the first one splits a key: `a-b` of `c` is not `a` of `b-c`.
    assert_ne!(keys::lane("lane-head", "x"), keys::lane("lane", "head@x"));
    assert_ne!(keys::checkpoint("a-b", "c"), keys::checkpoint("a", "b-c"));
}

#[test]
fn a_lane_that_lists_a_prefix_twice_draws_two_cards_and_the_later_key_is_renamed() {
    let mut rt = window(Theme::Dark, fixtures::busy());
    update(&mut rt, |s| {
        s.activity.lanes[0].batches = ["b3", "b3", "b2", "b1"].map(String::from).to_vec();
    });
    let card = bk("batch", CLAUDE, "b3");
    let keys: Vec<String> = rt.elements().into_iter().filter_map(|e| e.key).collect();
    assert_eq!(
        keys.iter().filter(|k| **k == card).count(),
        1,
        "the first keeps the key"
    );
    assert_eq!(
        keys.iter()
            .filter(|k| **k == format!("{card}#dup1"))
            .count(),
        1,
        "the second is renamed by Rune: a copy of the row is a second card, not a lost one"
    );
    // Both cards have a Revert of their own, at two places, and Tab visits both.
    let reverts: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| e.key.as_deref() == Some(bk("revert", CLAUDE, "b3").as_str()))
        .collect();
    assert_eq!(reverts.len(), 2);
    assert_ne!(reverts[0].path, reverts[1].path);
    // The focus goes back to the one that opened the question, not to the first.
    let second = reverts[1].path.clone();
    let mut seen = Vec::new();
    for _ in 0..40 {
        key(&mut rt, rune::Key::Tab);
        let on = rt.elements().into_iter().find(|e| e.focused).unwrap();
        seen.push(on.path.clone());
        if on.path == second {
            break;
        }
    }
    assert_eq!(seen.last(), Some(&second), "Tab reaches the second Revert");
    key(&mut rt, rune::Key::Text(" ".into()));
    rest(&mut rt);
    key(&mut rt, rune::Key::Escape);
    rest(&mut rt);
    let on = rt
        .elements()
        .into_iter()
        .find(|e| e.focused)
        .map(|e| e.path);
    assert_eq!(on, Some(second), "back on the second Revert");
}
