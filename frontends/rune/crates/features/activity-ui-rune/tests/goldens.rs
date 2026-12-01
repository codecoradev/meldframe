//! The element tree of the panel for each state the web copies have, in both themes, as goldens (`tests/golden/<state>.<theme>.json`,
//! `meldframe-kit/1`: the elements with their rectangle, fill, border and ink, and the accessibility tree), byte stable across two runs.
//! A golden says where each part is and in what colour, and which names it has; it does not say how a focus ring or a dimmed control
//! looks (those are pixels).

mod common;

use common::*;
use meldframe_app_model::{BatchRef, CheckpointsStatus, Confirm, Event};
use meldframe_ui_rune::bound::Theme;
use serde_json::json;

/// The name of a theme in a golden's file name.
fn word(t: Theme) -> &'static str {
    match t {
        Theme::Dark => "dark",
        Theme::Light => "light",
    }
}

fn states(theme: Theme) -> Vec<(String, Rt)> {
    let open_all = |rt: &mut Rt| {
        for actor in ["agent:cursor", "person:ada"] {
            update(rt, |s| s.ui.set_lane(actor, true));
        }
    };
    let mut out = Vec::new();
    let mut add = |name: &str, rt: Rt| out.push((format!("{name}.{}", word(theme)), rt));
    add("busy", window(theme, fixtures::busy()));
    let mut all = window(theme, fixtures::busy());
    open_all(&mut all);
    add("lanes-open", all);
    let mut folded = window(theme, fixtures::busy());
    update(&mut folded, |s| s.ui.set_lane("agent:claude", false));
    add("lanes-folded", folded);
    let mut no_review = window(theme, fixtures::busy());
    update(&mut no_review, |s| {
        s.activity.can_review = false;
        s.activity.unreviewed_count = Some(0);
    });
    add("no-review", no_review);
    let mut headerless = window(theme, fixtures::busy());
    update(&mut headerless, |s| {
        s.activity.rows[0] = value(fixtures::row(
            "agent:claude",
            "b3",
            None,
            json!({"status": "headerless", "commands": null, "revertable": false, "summary": null, "canShow": false}),
        ));
    });
    add("headerless", headerless);
    add("empty-unknown", window(theme, fixtures::empty_unknown()));
    let mut revert = window(theme, fixtures::busy());
    update(&mut revert, |s| {
        s.confirm = Some(Confirm::revert(&BatchRef {
            actor: "agent:claude".into(),
            key_prefix: "b3".into(),
        }));
    });
    rest(&mut revert);
    add("question-revert", revert);
    let mut nothing = window(theme, fixtures::busy());
    update(&mut nothing, |s| {
        s.confirm = Some(Confirm::revert(&BatchRef {
            actor: "agent:claude".into(),
            key_prefix: "b2".into(),
        }));
    });
    rest(&mut nothing);
    add("question-revert-nothing", nothing);
    let mut restore = window(theme, fixtures::busy());
    update(&mut restore, |s| {
        s.confirm = Some(Confirm::Restore { id: "cp1".into() });
    });
    rest(&mut restore);
    add("question-restore", restore);
    let mut warning = window(theme, fixtures::busy());
    update(&mut warning, |s| {
        s.ui.saw(&[Event::Refused {
            code: "unknown_batch".into(),
        }]);
    });
    add("message-warning", warning);
    let mut info = window(theme, fixtures::busy());
    update(&mut info, |s| {
        s.ui.saw(&[Event::Reverted {
            requested: 4,
            skipped: vec![],
        }]);
    });
    add("message-info", info);
    let mut no_create = window(theme, fixtures::empty_unknown());
    update(&mut no_create, |s| s.status = CheckpointsStatus::Absent);
    add("create-absent", no_create);
    out
}

#[test]
fn each_state_in_both_themes_is_its_golden_and_the_same_bytes_twice() {
    for theme in Theme::ALL {
        for (name, rt) in states(theme) {
            golden(&name, &rt);
        }
    }
    // The second pass builds every state again: a golden that depended on how the window was reached would differ.
    for theme in Theme::ALL {
        for (name, rt) in states(theme) {
            golden(&name, &rt);
        }
    }
}

#[test]
fn the_two_themes_differ_in_colour_and_not_in_place() {
    let (dark, light) = (
        window(Theme::Dark, fixtures::busy()),
        window(Theme::Light, fixtures::busy()),
    );
    let (a, b) = (dark.elements(), light.elements());
    assert_eq!(a.len(), b.len());
    assert!(
        a.iter()
            .zip(&b)
            .all(|(x, y)| x.key == y.key && x.rect == y.rect),
        "the same rectangles"
    );
    assert!(
        a.iter().zip(&b).any(|(x, y)| x.fill.hex() != y.fill.hex()),
        "other colours"
    );
}
