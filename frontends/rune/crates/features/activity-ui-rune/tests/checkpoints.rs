//! The checkpoints of the panel on the app layer's rows: named, numbered by their change, attributed when a person made them, each with
//! Restore, and the words for none.

mod common;

use common::*;
use meldframe_ui_rune::bound::Theme;

fn busy() -> Rt {
    window(Theme::Dark, fixtures::busy())
}

#[test]
fn a_checkpoint_is_named_numbered_by_its_change_and_attributed_when_a_person_made_it() {
    let rt = busy();
    assert_eq!(
        text(&rt, "checkpoint-name-0").as_deref(),
        Some("Before the review")
    );
    assert_eq!(
        text(&rt, "checkpoint-seq-0").as_deref(),
        Some("After change 41")
    );
    assert_eq!(text(&rt, "checkpoint-by-0").as_deref(), Some("Made by ada"));
    assert_eq!(
        text(&rt, "checkpoint-name-1").as_deref(),
        Some("Before reverting claude's batch")
    );
    assert!(
        element(&rt, "checkpoint-by-1").is_none(),
        "only a manual one says who made it"
    );
    assert_eq!(
        text(&rt, "checkpoint-name-2").as_deref(),
        Some("Before claude's run")
    );
}

#[test]
fn a_checkpoint_card_is_a_named_group_with_a_restore_button_that_keeps_its_own_width() {
    let rt = busy();
    assert_eq!(
        element(&rt, "checkpoint-1")
            .and_then(|e| e.label)
            .as_deref(),
        Some("Before reverting claude's batch")
    );
    for i in 0..3 {
        let key = format!("restore-{i}");
        assert!(rect(&rt, &key)[2] < 160.0, "{key}: {:?}", rect(&rt, &key));
    }
}

#[test]
fn restore_asks_the_question_for_that_checkpoint() {
    let mut rt = busy();
    press(&mut rt, "restore-1");
    assert_eq!(
        rt.state.sent,
        ["Action(Activity { op: AskRestore { id: \"cp2\" } })"]
    );
}

#[test]
fn an_empty_list_says_what_makes_a_checkpoint() {
    let rt = window(Theme::Dark, fixtures::empty_unknown());
    assert!(
        text(&rt, "checkpoints-empty")
            .unwrap()
            .starts_with("No checkpoint yet.")
    );
    assert!(element(&rt, "restore-0").is_none());
    assert!(element(&busy(), "checkpoints-empty").is_none());
}
