//! The field over a text node (E8.3.8), through the real app layer and a headless Rune window: where it opens and with what, what a
//! keystroke, a commit, a leave and Escape send, and what the app layer comes to for each. No composition and no paste here
//! (`compose.rs`, `paste.rs`).

mod common;

use common::*;
use meldframe_app::{Action, CameraOp, TextEditOp};
use meldframe_camera::Point;
use meldframe_ui_rune::bound::Theme;
use rune::{Key, Mods};

fn commit_of(id: &str, text: &str) -> Action {
    Action::TextEdit {
        op: TextEditOp::Commit {
            id: id.into(),
            text: text.into(),
        },
    }
}

fn same(a: &Action, b: &Action) -> bool {
    serde_json::to_value(a).unwrap() == serde_json::to_value(b).unwrap()
}

#[test]
fn nothing_is_drawn_while_no_edit_is_open_and_a_node_that_is_not_a_text_does_not_open_one() {
    let mut rt = window(Theme::Dark);
    assert!(element(&rt, "text-layer").is_none());
    begin(&mut rt, "r1");
    assert!(rt.state.app.state().text_edit.is_none());
    assert!(element(&rt, "text-layer").is_none());
}

#[test]
fn an_edit_opens_the_field_at_the_nodes_box_with_its_text_selected_and_the_focus_in_it() {
    let mut rt = window(Theme::Dark);
    begin(&mut rt, "t1");
    let field = element(&rt, "text-field").expect("the field is drawn");
    // The node is at 40, 60 and 200 wide; the canvas stand-in starts at the window's top left.
    assert_eq!(
        (field.rect[0], field.rect[1], field.rect[2]),
        (40.0, 60.0, 200.0)
    );
    assert!(field.rect[3] >= 24.0, "a hit area: {:?}", field.rect);
    let edit = rt.state.ui.edit();
    assert_eq!(edit.text, "Hello");
    assert_eq!((edit.anchor, edit.focus), (0, 5), "all of it is selected");
    assert!(edit.focused, "the focus is in the field");
    assert_eq!(rt.state.ui.id(), Some("t1"));
    // The runtime agrees: the element that has the focus is the field's editor.
    let focused: Vec<_> = rt.elements().into_iter().filter(|e| e.focused).collect();
    assert_eq!(focused.len(), 1);
    assert!(
        focused[0].path.contains("text-field"),
        "{:?}",
        focused[0].path
    );
    assert!(rt.state.sent.is_empty(), "opening sends nothing");
}

#[test]
fn the_field_follows_the_camera_the_app_layer_holds() {
    let mut rt = window(Theme::Dark);
    begin(&mut rt, "t1");
    act(
        &mut rt,
        Action::Camera {
            op: CameraOp::ZoomAt {
                factor: 2.0,
                at: Point { x: 0.0, y: 0.0 },
            },
        },
    );
    let field = element(&rt, "text-field").expect("the field is drawn");
    // Zoom 2 about the top left corner: the box is at 80, 120 and 400 wide, and the text is as large as the canvas draws it.
    assert_eq!(
        (field.rect[0], field.rect[1], field.rect[2]),
        (80.0, 120.0, 400.0)
    );
    act(
        &mut rt,
        Action::Camera {
            op: CameraOp::Pan {
                dx: 10.0,
                dy: -20.0,
            },
        },
    );
    let field = element(&rt, "text-field").expect("the field is drawn");
    assert_eq!((field.rect[0], field.rect[1]), (90.0, 100.0));
}

#[test]
fn a_keystroke_changes_the_draft_and_sends_nothing_and_writes_no_op() {
    let mut rt = window(Theme::Dark);
    begin(&mut rt, "t1");
    type_text(&mut rt, "Bye");
    assert_eq!(rt.state.ui.text(), "Bye", "typing replaces the selection");
    assert!(rt.state.sent.is_empty());
    assert!(rt.state.ops.is_empty());
    assert_eq!(
        rt.state.node_text("t1"),
        "Hello",
        "the file has the old text"
    );
}

#[test]
fn command_return_commits_once_as_one_op_and_one_undo_step() {
    let mut rt = window(Theme::Dark);
    begin(&mut rt, "t1");
    type_text(&mut rt, "Bye");
    press(&mut rt, Key::Enter, cmd());
    assert_eq!(rt.state.sent.len(), 1);
    assert!(
        same(&rt.state.sent[0], &commit_of("t1", "Bye")),
        "{:?}",
        rt.state.sent
    );
    assert_eq!(rt.state.ops.len(), 1, "one op for the whole text");
    assert_eq!(rt.state.node_text("t1"), "Bye");
    assert!(
        rt.state.app.state().text_edit.is_none(),
        "the app layer closed the edit"
    );
    assert!(
        element(&rt, "text-layer").is_none(),
        "and the field is gone"
    );
    // More frames and a click elsewhere find no field to commit from a second time.
    rt.pointer_down(500.0, 300.0);
    settle(&mut rt);
    assert_eq!(rt.state.sent.len(), 1);
    // One undo step takes the whole text back.
    act(&mut rt, Action::Undo {});
    assert_eq!(rt.state.node_text("t1"), "Hello");
}

#[test]
fn leaving_the_field_commits_the_text_typed() {
    let mut rt = window(Theme::Dark);
    begin(&mut rt, "t1");
    type_text(&mut rt, "Left");
    rt.pointer_down(500.0, 300.0);
    settle(&mut rt);
    assert_eq!(rt.state.sent.len(), 1, "{:?}", rt.state.sent);
    assert!(same(&rt.state.sent[0], &commit_of("t1", "Left")));
    assert_eq!(rt.state.node_text("t1"), "Left");
}

#[test]
fn a_commit_of_the_text_the_edit_began_with_is_sent_and_makes_no_op_and_no_undo_step() {
    let mut rt = window(Theme::Dark);
    begin(&mut rt, "t1");
    press(&mut rt, Key::Enter, cmd());
    // The view sends the commit and the app layer decides it comes to nothing (`tests/text_edit.rs` of `meldframe-app`).
    assert_eq!(rt.state.sent.len(), 1);
    assert!(rt.state.ops.is_empty());
    assert!(!rt.state.app.state().history.can_undo);
    assert!(rt.state.app.state().text_edit.is_none());
}

#[test]
fn escape_cancels_and_the_draft_is_not_in_the_file() {
    let mut rt = window(Theme::Dark);
    begin(&mut rt, "t1");
    type_text(&mut rt, "Never");
    press(&mut rt, Key::Escape, Mods::default());
    assert_eq!(rt.state.sent.len(), 1);
    assert!(same(
        &rt.state.sent[0],
        &Action::TextEdit {
            op: TextEditOp::Cancel {}
        }
    ));
    assert!(rt.state.ops.is_empty());
    assert_eq!(rt.state.node_text("t1"), "Hello");
    assert!(rt.state.app.state().text_edit.is_none());
    assert!(element(&rt, "text-layer").is_none());
    assert_eq!(
        rt.state.ui.text(),
        "",
        "a closed edit leaves no draft behind"
    );
}

#[test]
fn return_alone_is_a_line_break_and_not_a_commit_and_a_commit_after_it_carries_the_break() {
    let mut rt = window(Theme::Dark);
    begin(&mut rt, "t1");
    type_text(&mut rt, "A");
    press(&mut rt, Key::Enter, Mods::default());
    assert_eq!(rt.state.ui.text(), "A\n");
    type_text(&mut rt, "B");
    assert!(rt.state.sent.is_empty(), "{:?}", rt.state.sent);
    assert!(rt.state.app.state().text_edit.is_some());
    press(&mut rt, Key::Enter, cmd());
    assert!(
        same(&rt.state.sent[0], &commit_of("t1", "A\nB")),
        "{:?}",
        rt.state.sent
    );
    assert_eq!(rt.state.node_text("t1"), "A\nB");
}

#[test]
fn an_edit_that_moves_to_another_node_gets_the_draft_of_that_node_and_commits_to_it() {
    let mut rt = window(Theme::Dark);
    begin(&mut rt, "t1");
    type_text(&mut rt, "First");
    begin(&mut rt, "t2");
    assert_eq!(rt.state.ui.id(), Some("t2"));
    assert_eq!(
        rt.state.ui.text(),
        "Other",
        "a draft of the new node, not the typed one"
    );
    let field = element(&rt, "text-field").expect("the field");
    assert_eq!(field.rect[1], 120.0, "at the second node");
    type_text(&mut rt, "Second");
    press(&mut rt, Key::Enter, cmd());
    assert!(
        same(&rt.state.sent[0], &commit_of("t2", "Second")),
        "{:?}",
        rt.state.sent
    );
    assert_eq!(rt.state.node_text("t1"), "Hello");
    assert_eq!(rt.state.node_text("t2"), "Second");
}
