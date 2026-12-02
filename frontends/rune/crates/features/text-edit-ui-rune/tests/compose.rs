//! The input method's composition in the field (C7, `docs/spikes/rune-desktop-spike.md` section 10), as far as a headless runtime can
//! hold it: `Ime::Preedit` and `Ime::Commit` events sent to the focused field, what the draft holds, and what the app layer was sent.
//! This proves how the field and the app layer are wired; it does not prove a real input method, which draws its own candidate window
//! and decides for itself what it does with a Return or an Escape (a manual script for a real input method comes with the slice that mounts the field in the shell).

mod common;

use common::*;
use meldframe_app::{Action, TextEditOp};
use meldframe_protocol::Command;
use meldframe_ui_rune::bound::Theme;
use rune::{Ime, Key, Mods};

fn preedit(rt: &mut Rt, text: &str) {
    rt.ime(Ime::Preedit(
        text.into(),
        Some((text.len(), text.len())),
        Vec::new(),
    ));
    settle(rt);
}

fn commit_ime(rt: &mut Rt, text: &str) {
    rt.ime(Ime::Commit(text.into()));
    settle(rt);
}

fn open() -> Rt {
    let mut rt = window(Theme::Dark);
    begin(&mut rt, "t1");
    rt
}

fn is_cancel(a: &Action) -> bool {
    matches!(
        a,
        Action::TextEdit {
            op: TextEditOp::Cancel {}
        }
    )
}

#[test]
fn marked_text_is_in_the_field_and_not_in_the_text_and_sends_nothing_while_it_changes() {
    let mut rt = open();
    // K1 (the marked text shown at the caret, in the field) and K2 (no op for marked text, and none while it changes).
    for marked in ["に", "にほ", "にほん", "日本"] {
        preedit(&mut rt, marked);
        let edit = rt.state.ui.edit();
        assert!(edit.is_composing());
        assert_eq!(edit.preedit().map(|p| p.0), Some(marked));
        assert_eq!(
            edit.text, "Hello",
            "the marked text is never part of the text"
        );
        assert!(rt.state.sent.is_empty(), "{:?}", rt.state.sent);
        assert!(rt.state.ops.is_empty());
    }
    assert_eq!(rt.state.node_text("t1"), "Hello");
}

#[test]
fn return_and_escape_while_text_is_marked_neither_commit_nor_cancel() {
    let mut rt = open();
    preedit(&mut rt, "にほ");
    // K3: they belong to the input method. Rune consumes them before the field's own handlers, which this holds.
    for (key, mods) in [
        (Key::Enter, Mods::default()),
        (Key::Enter, cmd()),
        (Key::Escape, Mods::default()),
    ] {
        press(&mut rt, key, mods);
        assert!(rt.state.sent.is_empty(), "{:?}", rt.state.sent);
        assert!(
            rt.state.app.state().text_edit.is_some(),
            "the edit is still open"
        );
        assert!(rt.state.ui.edit().is_composing());
    }
    assert!(rt.state.ops.is_empty());
}

#[test]
fn the_converted_text_is_one_commit_with_the_whole_text_and_one_undo_step() {
    let mut rt = open();
    preedit(&mut rt, "にほん");
    commit_ime(&mut rt, "日本");
    assert!(!rt.state.ui.edit().is_composing());
    assert_eq!(
        rt.state.ui.text(),
        "日本",
        "the converted text replaced the selection"
    );
    assert!(
        rt.state.sent.is_empty(),
        "an input method's commit is the field's, not the app layer's"
    );
    press(&mut rt, Key::Enter, cmd());
    // K2: one op for the whole text.
    assert_eq!(rt.state.sent.len(), 1);
    assert_eq!(rt.state.ops.len(), 1);
    assert!(
        matches!(&rt.state.ops[0], Command::UpdateNode { id, patch } if id == "t1" && patch.text.as_deref() == Some("日本"))
    );
    assert_eq!(rt.state.node_text("t1"), "日本");
    act(&mut rt, Action::Undo {});
    assert_eq!(
        rt.state.node_text("t1"),
        "Hello",
        "one undo restores the text from before the edit"
    );
}

#[test]
fn escape_with_nothing_marked_closes_the_field_and_the_draft_is_not_in_the_file() {
    let mut rt = open();
    preedit(&mut rt, "にほ");
    // The input method cancels its marked text (a real one does this on its Escape): an empty preedit ends the composition.
    preedit(&mut rt, "");
    assert!(!rt.state.ui.edit().is_composing());
    assert_eq!(
        rt.state.ui.text(),
        "Hello",
        "the field keeps the text from before it"
    );
    assert!(rt.state.sent.is_empty());
    press(&mut rt, Key::Escape, Mods::default());
    assert_eq!(rt.state.sent.len(), 1);
    assert!(is_cancel(&rt.state.sent[0]));
    assert!(rt.state.ops.is_empty());
    assert_eq!(rt.state.node_text("t1"), "Hello");
    assert!(rt.state.app.state().text_edit.is_none());
}

#[test]
fn a_node_deleted_by_someone_else_closes_the_field_with_text_marked_and_nothing_is_sent_for_the_draft()
 {
    let mut rt = open();
    type_text(&mut rt, "Draft");
    preedit(&mut rt, "にほ");
    let before = rt.state.changed;
    // K4: another actor removes the node while the field is open and text is marked.
    rt.update(|s, _| s.remote(Command::RemoveNode { id: "t1".into() }));
    settle(&mut rt);
    assert!(
        rt.state.app.state().text_edit.is_none(),
        "the app layer closed the edit"
    );
    assert!(
        element(&rt, "text-layer").is_none(),
        "and the field is gone"
    );
    assert_eq!(rt.state.ui.id(), None);
    assert_eq!(
        rt.state.refused,
        vec!["not_found".to_string()],
        "the notice, once"
    );
    assert_eq!(rt.state.changed, before + 1);
    assert!(
        rt.state.sent.is_empty(),
        "no commit and no cancel from the view: {:?}",
        rt.state.sent
    );
    assert!(rt.state.ops.is_empty(), "no op for the draft");
    // More frames and a click elsewhere change nothing.
    rt.pointer_down(500.0, 300.0);
    settle(&mut rt);
    assert!(rt.state.sent.is_empty());
    assert!(rt.state.ops.is_empty());
}

#[test]
fn leaving_the_field_with_text_marked_finishes_the_composition_and_commits_once() {
    let mut rt = open();
    type_text(&mut rt, "ab");
    preedit(&mut rt, "c");
    rt.pointer_down(500.0, 300.0);
    settle(&mut rt);
    // Rune finishes an open composition before the leave is reported (as a browser keeps it): the marked text is text by then.
    assert_eq!(rt.state.sent.len(), 1, "{:?}", rt.state.sent);
    assert_eq!(rt.state.node_text("t1"), "abc");
    assert_eq!(rt.state.ops.len(), 1);
    assert!(rt.state.app.state().text_edit.is_none());
}

#[test]
fn a_composition_in_a_field_of_another_node_does_not_reach_the_first() {
    let mut rt = open();
    preedit(&mut rt, "x");
    begin(&mut rt, "t2");
    assert_eq!(rt.state.ui.id(), Some("t2"));
    assert!(
        !rt.state.ui.edit().is_composing(),
        "a fresh draft has no marked text"
    );
    assert_eq!(rt.state.ui.text(), "Other");
    assert!(rt.state.sent.is_empty());
    assert!(rt.state.ops.is_empty());
}
