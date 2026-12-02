//! A text the file refuses at the commit (E8.3.8): the view does not cap, the file does (a node's text is at most 20,000 characters,
//! `limit`), and the app layer leaves the edit open on the same node and text, so the draft stays in the field. What the person does
//! next (Escape, a shorter text, pressing again) is the field's usual contract.

mod common;

use common::*;
use meldframe_app::{Action, App, TextEditOp};
use meldframe_protocol::Command;
use meldframe_ui_rune::bound::Theme;
use rune::{Key, Mods};
use text_edit_ui_rune::TextUi;

const LONG: usize = 20_001;

fn commit_text(a: &Action) -> Option<(&str, usize)> {
    match a {
        Action::TextEdit {
            op: TextEditOp::Commit { id, text },
        } => Some((id, text.chars().count())),
        _ => None,
    }
}

/// An edit on `t1` with a pasted draft of a text over the cap, committed once with Command and Return: the file refuses it.
fn refused() -> Rt {
    let mut rt = window(Theme::Dark);
    begin(&mut rt, "t1");
    rt.paste("x".repeat(LONG));
    settle(&mut rt);
    press(&mut rt, Key::Enter, cmd());
    rt
}

#[test]
fn a_text_over_the_cap_is_refused_once_and_the_edit_stays_open_with_the_draft_in_the_field() {
    let mut rt = window(Theme::Dark);
    begin(&mut rt, "t1");
    rt.paste("x".repeat(LONG));
    settle(&mut rt);
    let caret = (rt.state.ui.edit().anchor, rt.state.ui.edit().focus);
    press(&mut rt, Key::Enter, cmd());
    assert_eq!(rt.state.sent.len(), 1);
    assert_eq!(
        commit_text(&rt.state.sent[0]).map(|c| (c.0.to_string(), c.1)),
        Some(("t1".to_string(), LONG))
    );
    assert!(rt.state.ops.is_empty(), "no op");
    assert_eq!(rt.state.refused, vec!["limit".to_string()]);
    assert_eq!(rt.state.node_text("t1"), "Hello");
    let open = rt.state.app.state().text_edit.clone().expect("still open");
    assert_eq!((open.id.as_str(), open.text.as_str()), ("t1", "Hello"));
    assert_eq!(rt.state.ui.id(), Some("t1"));
    assert_eq!(
        rt.state.ui.text().chars().count(),
        LONG,
        "the draft is kept"
    );
    assert_eq!(
        (rt.state.ui.edit().anchor, rt.state.ui.edit().focus),
        caret,
        "the caret is where it was"
    );
    assert!(
        element(&rt, "text-field").is_some(),
        "the field is still drawn"
    );
    assert_eq!(
        rt.state.changed, 1,
        "only the begin: the refusal did not change the edit"
    );
}

#[test]
fn the_draft_follows_the_app_layer_only_when_the_edit_changes_not_when_a_commit_was_refused() {
    // `TextUi::sync` without a window: an edit that stays open on the same node keeps what the person typed, and does not
    // go back to the text of the node.
    let mut app = App::new("person:ada", "c0", 1, nodes(), 0).expect("the app loads");
    app.dispatch(Action::Connected { now_ms: 0 });
    let mut ui = TextUi::default();
    app.dispatch(Action::TextEdit {
        op: TextEditOp::Begin { id: "t1".into() },
    });
    ui.sync(app.state());
    ui.edit_mut().text = "x".repeat(LONG);
    ui.edit_mut().anchor = 3;
    ui.edit_mut().focus = 7;
    app.dispatch(Action::TextEdit {
        op: TextEditOp::Commit {
            id: "t1".into(),
            text: ui.text().to_string(),
        },
    });
    assert!(
        app.state().text_edit.is_some(),
        "the app layer kept the edit"
    );
    ui.sync(app.state());
    assert_eq!(ui.id(), Some("t1"));
    assert_eq!(ui.text().chars().count(), LONG);
    assert_eq!((ui.edit().anchor, ui.edit().focus), (3, 7));
    // A cancel ends it, and the next edit starts from the node's text again.
    app.dispatch(Action::TextEdit {
        op: TextEditOp::Cancel {},
    });
    ui.sync(app.state());
    assert_eq!(ui.id(), None);
    app.dispatch(Action::TextEdit {
        op: TextEditOp::Begin { id: "t1".into() },
    });
    ui.sync(app.state());
    assert_eq!(ui.text(), "Hello");
}

#[test]
fn pressing_again_with_the_same_text_is_refused_again() {
    let mut rt = refused();
    press(&mut rt, Key::Enter, cmd());
    assert_eq!(rt.state.sent.len(), 2);
    assert_eq!(
        rt.state.refused,
        vec!["limit".to_string(), "limit".to_string()]
    );
    assert!(rt.state.app.state().text_edit.is_some());
    assert_eq!(rt.state.ui.text().chars().count(), LONG);
}

#[test]
fn escape_after_a_refusal_closes_the_edit_with_no_op_and_the_file_is_as_it_was() {
    let mut rt = refused();
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.app.state().text_edit.is_none());
    assert!(element(&rt, "text-layer").is_none());
    assert!(rt.state.ops.is_empty());
    assert_eq!(rt.state.node_text("t1"), "Hello");
    assert_eq!(rt.state.refused.len(), 1, "no second notice");
    assert_eq!(rt.state.ui.id(), None);
}

#[test]
fn a_shorter_text_after_a_refusal_commits_as_one_op_and_one_undo_step() {
    let mut rt = refused();
    rt.update(|s, _| {
        let edit = s.ui.edit_mut();
        edit.anchor = 0;
        edit.focus = edit.text.len();
    });
    type_text(&mut rt, "Short");
    assert_eq!(
        rt.state.ui.text(),
        "Short",
        "the person shortened the draft"
    );
    press(&mut rt, Key::Enter, cmd());
    assert_eq!(
        rt.state.refused,
        vec!["limit".to_string()],
        "no new refusal"
    );
    assert_eq!(rt.state.ops.len(), 1);
    assert!(
        matches!(&rt.state.ops[0], Command::UpdateNode { id, patch } if id == "t1" && patch.text.as_deref() == Some("Short"))
    );
    assert_eq!(rt.state.node_text("t1"), "Short");
    assert!(rt.state.app.state().text_edit.is_none());
    assert!(element(&rt, "text-layer").is_none());
    act(&mut rt, Action::Undo {});
    assert_eq!(rt.state.node_text("t1"), "Hello", "one undo takes it back");
}

#[test]
fn a_node_deleted_by_someone_else_after_a_refusal_closes_the_edit_and_says_so_once() {
    let mut rt = refused();
    rt.update(|s, _| s.remote(Command::RemoveNode { id: "t1".into() }));
    settle(&mut rt);
    assert!(rt.state.app.state().text_edit.is_none());
    assert_eq!(rt.state.ui.id(), None);
    assert!(element(&rt, "text-layer").is_none());
    assert_eq!(
        rt.state.refused,
        vec!["limit".to_string(), "not_found".to_string()]
    );
    assert!(rt.state.ops.is_empty());
}
