//! The states of the panel that have goldens (`goldens.rs`) and that the glossary scan reads (`glossary.rs`): one place, so that a state
//! added for a golden is scanned too.

use super::*;
use meldframe_app_model::{BatchRef, CheckpointsStatus, Confirm, Event};
use meldframe_ui_rune::bound::Theme;
use serde_json::json;

/// The name of a theme in a golden's file name.
pub fn word(t: Theme) -> &'static str {
    match t {
        Theme::Dark => "dark",
        Theme::Light => "light",
    }
}

pub fn states(theme: Theme) -> Vec<(String, Rt)> {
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
