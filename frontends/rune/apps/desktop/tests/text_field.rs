//! The field of a text edit in the desktop shell (E8.3.8): two quick clicks on a text node begin an edit through the app layer's own
//! double click, the field is laid over the canvas at the node, and a commit, a cancel and a node deleted by someone else go through
//! `State` as they would in a window. The field's own rules (what it sends, composition, paste) are `text-edit-ui-rune`'s tests; what
//! this holds is that the shell begins an edit, mounts the field in both roots and keeps the draft and the app layer together.

use meldframe_app::{Action, Effect, Frame, Overlay, OverlayOp, TextEditOp};
use meldframe_camera::rect_to_screen;
use meldframe_desktop::editor::Root;
use meldframe_desktop::{State, headless};
use meldframe_protocol::{Command, Node};
use rune::{Ime, Key, KeyEvent, Mods, PhysicalKeyCode, Runtime};
use serde_json::json;

#[allow(dead_code)]
mod common;
use common::golden;
use common::rig::*;

/// A page with a text node at 100, 100 (200 by 30) and a rectangle.
fn text_state() -> State {
    let size = 16;
    let nodes: Vec<Node> = serde_json::from_value(json!([
        {"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560},
        {"id": "t1", "type": "text", "name": "Title", "parentId": "root", "x": 100, "y": 100, "w": 200, "h": 30,
         "text": "Hello", "fontSize": size},
        {"id": "r1", "type": "rect", "name": "Box", "parentId": "root", "x": 450, "y": 120, "w": 100, "h": 60}
    ]))
    .expect("the fixture parses");
    State::with_nodes(nodes, true)
}

/// The middle of the text node, in points of the canvas.
const AT: (f32, f32) = (200.0, 115.0);

fn sent_ops(rt: &Runtime<State>) -> Vec<Command> {
    rt.state
        .outbox()
        .iter()
        .flat_map(|e| match e {
            Effect::SendOps { ops } => ops.iter().map(|o| o.command.clone()).collect(),
            _ => Vec::new(),
        })
        .collect()
}

fn text_of(rt: &Runtime<State>, id: &str) -> String {
    app(rt)
        .nodes()
        .iter()
        .find(|n| n.id == id)
        .map(|n| n.text.clone())
        .expect("the node")
}

fn key(rt: &mut Runtime<State>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(0.0);
}

fn type_text(rt: &mut Runtime<State>, text: &str) {
    key(rt, Key::Text(text.into()), Mods::default());
}

fn cmd() -> Mods {
    Mods {
        cmd: true,
        ..Mods::default()
    }
}

/// Two clicks at a point of the canvas with a real clock between them: the runtime's clock moves a tenth of a second, which is
/// the `at_ms` the canvas sends with each (`canvas_ui_rune::now_ms`), so the app layer's rule for a double click is what answers.
fn quick_clicks(rt: &mut Runtime<State>, x: f32, y: f32) {
    click(rt, x, y);
    rt.frame(0.1);
    click(rt, x, y);
}

/// A runtime on the text page with an edit begun by two clicks on the node.
fn editing() -> Runtime<State> {
    let mut rt = runtime(text_state);
    click(&mut rt, AT.0, AT.1);
    click(&mut rt, AT.0, AT.1);
    rt
}

fn editing_of(rt: &Runtime<State>) -> Option<String> {
    app(rt).state().text_edit.as_ref().map(|e| e.id.clone())
}

#[test]
fn two_quick_clicks_on_a_text_node_begin_an_edit_and_the_field_is_at_the_node() {
    let mut rt = runtime(text_state);
    click(&mut rt, AT.0, AT.1);
    assert_eq!(
        editing_of(&rt),
        None,
        "one click selects and begins nothing"
    );
    assert!(rect(&rt, "text-field").is_none());
    click(&mut rt, AT.0, AT.1);
    assert_eq!(editing_of(&rt).as_deref(), Some("t1"));
    // The field is where the app layer's own functions put the node on the screen.
    let world = app(&rt).world_rect("t1").expect("the node is in the scene");
    assert_rect(
        &rt,
        "text-field",
        &rect_to_screen(&app(&rt).state().camera, &world),
    );
}

#[test]
fn two_clicks_a_second_apart_are_not_a_double_click() {
    let mut rt = runtime(text_state);
    click(&mut rt, AT.0, AT.1);
    rt.frame(1.0);
    click(&mut rt, AT.0, AT.1);
    assert_eq!(editing_of(&rt), None);
}

#[test]
fn two_quick_clicks_on_a_rectangle_begin_nothing_where_the_same_clicks_on_a_text_begin_an_edit() {
    // The control: with the clock the clicks carry, two clicks on the text are the app layer's double click. Without it the
    // rectangle's result would hold for any clicks, a missing clock included.
    let mut control = runtime(text_state);
    quick_clicks(&mut control, AT.0, AT.1);
    assert_eq!(editing_of(&control).as_deref(), Some("t1"));
    let mut rt = runtime(text_state);
    quick_clicks(&mut rt, 500.0, 150.0);
    assert_eq!(app(&rt).state().selection, vec!["r1".to_string()]);
    assert_eq!(
        editing_of(&rt),
        None,
        "a double click on a node that is not a text edits nothing"
    );
    assert!(rect(&rt, "text-field").is_none());
}

#[test]
fn typing_and_command_return_make_one_op_and_the_undo_button_takes_it_back() {
    let mut rt = editing();
    type_text(&mut rt, "Bye");
    assert!(sent_ops(&rt).is_empty(), "a keystroke writes no op");
    key(&mut rt, Key::Enter, cmd());
    assert_eq!(sent_ops(&rt).len(), 1);
    assert!(
        matches!(&sent_ops(&rt)[0], Command::UpdateNode { id, patch } if id == "t1" && patch.text.as_deref() == Some("Bye"))
    );
    assert_eq!(text_of(&rt, "t1"), "Bye");
    assert_eq!(editing_of(&rt), None);
    assert!(rect(&rt, "text-field").is_none());
    let [x, y, w, h] = rect(&rt, "undo").expect("the Undo button");
    click_at_window(&mut rt, x + w / 2.0, y + h / 2.0);
    assert_eq!(
        text_of(&rt, "t1"),
        "Hello",
        "one undo restores the text from before the edit"
    );
}

fn click_at_window(rt: &mut Runtime<State>, x: f32, y: f32) {
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
}

#[test]
fn escape_closes_the_field_and_the_draft_is_not_in_the_file() {
    let mut rt = editing();
    type_text(&mut rt, "Never");
    key(&mut rt, Key::Escape, Mods::default());
    assert_eq!(editing_of(&rt), None);
    assert!(rect(&rt, "text-field").is_none());
    assert!(sent_ops(&rt).is_empty());
    assert_eq!(text_of(&rt, "t1"), "Hello");
}

#[test]
fn a_text_the_file_refuses_leaves_the_field_open_on_the_draft_and_escape_closes_it_with_no_op() {
    let mut rt = editing();
    // The edit opens with all the text selected, so this replaces it with a text one past the file's limit of 20,000 characters.
    type_text(&mut rt, &"x".repeat(20_001));
    key(&mut rt, Key::Enter, cmd());
    assert_eq!(
        editing_of(&rt).as_deref(),
        Some("t1"),
        "the edit is still open"
    );
    assert!(rect(&rt, "text-field").is_some(), "and its field is drawn");
    assert!(sent_ops(&rt).is_empty(), "nothing was written");
    assert_eq!(text_of(&rt, "t1"), "Hello");
    // The draft is still in the field: a Return of the person's again is the same commit and is refused the same way.
    key(&mut rt, Key::Enter, cmd());
    assert_eq!(editing_of(&rt).as_deref(), Some("t1"));
    assert!(sent_ops(&rt).is_empty());
    key(&mut rt, Key::Escape, Mods::default());
    assert_eq!(editing_of(&rt), None);
    assert!(rect(&rt, "text-field").is_none());
    assert!(sent_ops(&rt).is_empty());
    assert_eq!(text_of(&rt, "t1"), "Hello");
}

#[test]
fn a_press_and_a_drag_inside_the_field_select_text_and_do_not_move_the_node() {
    // The same gesture with no edit open moves the node: that is what the field takes the press away from.
    let mut control = runtime(text_state);
    press(&mut control, 110.0, 115.0);
    drag_to(&mut control, 130.0, 115.0);
    release(&mut control, 130.0, 115.0);
    assert_eq!(
        sent_ops(&control).len(),
        1,
        "a move: {:?}",
        sent_ops(&control)
    );
    let mut rt = editing();
    let before = app(&rt).world_rect("t1").expect("the node");
    // The press and the drag are inside the field, over the letters of "Hello": the field's own text area takes them and puts a
    // caret and then a selection of a part of the text in the draft.
    press(&mut rt, 110.0, 115.0);
    drag_to(&mut rt, 130.0, 115.0);
    release(&mut rt, 130.0, 115.0);
    assert_eq!(app(&rt).world_rect("t1"), Some(before));
    assert!(sent_ops(&rt).is_empty(), "{:?}", sent_ops(&rt));
    // What the selection is, read the way a person would: typing replaces the selected part and keeps the rest. A field that never
    // got the press still has all of the text selected (the edit began with it so), and typing would leave only the new text.
    type_text(&mut rt, "Z");
    key(&mut rt, Key::Enter, cmd());
    let ops = sent_ops(&rt);
    assert_eq!(ops.len(), 1, "{ops:?}");
    let Command::UpdateNode { patch, .. } = &ops[0] else {
        panic!("one update of the node: {ops:?}");
    };
    let text = patch.text.clone().expect("the text");
    assert!(
        text.starts_with('H') && text.contains('Z') && text.chars().count() < 5 && text != "Z",
        "a part of Hello was replaced: {text:?}"
    );
}

#[test]
fn a_node_deleted_by_someone_else_closes_the_field_with_text_marked_and_no_op_is_sent() {
    let mut rt = editing();
    type_text(&mut rt, "Draft");
    rt.ime(Ime::Preedit("x".into(), None, Vec::new()));
    rt.frame(0.0);
    act(
        &mut rt,
        vec![Action::Frame {
            now_ms: 1,
            frame: Frame::Event {
                seq: 1,
                actor: "agent:claude".into(),
                key: Some("k".into()),
                command: Command::RemoveNode { id: "t1".into() },
            },
        }],
    );
    assert_eq!(editing_of(&rt), None);
    assert!(rect(&rt, "text-field").is_none());
    assert!(sent_ops(&rt).is_empty(), "nothing is sent for the draft");
}

#[test]
fn two_quick_clicks_in_the_editor_root_show_the_field_at_the_nodes_box_in_the_canvas() {
    let size = (1440.0, 900.0);
    let mut rt = headless::runtime_of(Root::Editor, size, text_state);
    let host = rect(&rt, "canvas-host").expect("the canvas");
    // The node's box on the screen of the canvas, by the app layer's own functions, and the middle of it in the window.
    let world = app(&rt).world_rect("t1").expect("the node");
    let at = rect_to_screen(&app(&rt).state().camera, &world);
    let (x, y) = (
        host[0] + at.x as f32 + at.w as f32 / 2.0,
        host[1] + at.y as f32 + at.h as f32 / 2.0,
    );
    click_at_window(&mut rt, x, y);
    assert_eq!(
        editing_of(&rt),
        None,
        "one click selects and begins nothing"
    );
    assert!(rect(&rt, "text-field").is_none());
    rt.frame(0.1);
    click_at_window(&mut rt, x, y);
    assert_eq!(editing_of(&rt).as_deref(), Some("t1"));
    let field = rect(&rt, "text-field").expect("the field is in the editor root");
    let want = [
        host[0] + at.x as f32,
        host[1] + at.y as f32,
        at.w as f32,
        at.h as f32,
    ];
    assert!(
        near(field, want),
        "{field:?} in a canvas at {host:?} for {at:?}: want {want:?}"
    );
}

#[test]
fn the_window_with_the_field_open_is_its_golden_in_both_roots() {
    let mut bar = runtime(text_state);
    act(
        &mut bar,
        vec![Action::TextEdit {
            op: TextEditOp::Begin { id: "t1".into() },
        }],
    );
    golden("text_field_bar.json", headless::tree_text(&bar).as_bytes());
    let size = (1440.0, 900.0);
    let mut editor = headless::runtime_of(Root::Editor, size, text_state);
    act(
        &mut editor,
        vec![Action::TextEdit {
            op: TextEditOp::Begin { id: "t1".into() },
        }],
    );
    let mut text =
        serde_json::to_string_pretty(&headless::tree_sized(&editor, size)).expect("json");
    text.push('\n');
    golden("text_field_editor.json", text.as_bytes());
}

#[test]
fn return_on_a_selected_text_begins_an_edit_through_the_key_table() {
    let mut rt = runtime(text_state);
    click(&mut rt, AT.0, AT.1);
    assert_eq!(editing_of(&rt), None);
    key(&mut rt, Key::Enter, Mods::default());
    assert_eq!(editing_of(&rt).as_deref(), Some("t1"));
    assert!(rect(&rt, "text-field").is_some());
}

#[test]
fn a_command_key_with_the_field_open_is_text_for_the_field_and_not_an_editor_command() {
    let ctrl = Mods {
        ctrl: true,
        cmd: true,
        ..Mods::default()
    };
    // The palette key opens the palette from the page ...
    let mut page = runtime(text_state);
    page.state.set_mac(false);
    key(&mut page, Key::Command('k'), ctrl);
    assert_eq!(app(&page).state().overlay, Some(Overlay::Palette));
    // ... and not while the field of an edit has the focus: the shell says that focus is a field (`KeyFocus::TextField`).
    let mut rt = editing();
    rt.state.set_mac(false);
    key(&mut rt, Key::Command('k'), ctrl);
    assert_eq!(app(&rt).state().overlay, None);
    assert_eq!(
        editing_of(&rt).as_deref(),
        Some("t1"),
        "the edit is still open"
    );
}

#[test]
fn opening_the_palette_over_an_edit_commits_the_draft_by_the_blur_and_the_palette_key_still_reaches_the_app_layer()
 {
    // The palette's search field is keyed like the editor's (`input`). The app layer does not end a text edit when an overlay opens:
    // the editor's field loses the focus and its blur sends the draft as one commit, which ends the edit. After that the palette key
    // typed in the palette's field reaches the app layer and closes it.
    let mut rt = editing();
    rt.state.set_mac(false);
    type_text(&mut rt, "!");
    assert_eq!(editing_of(&rt).as_deref(), Some("t1"));
    act(
        &mut rt,
        vec![Action::Overlay {
            op: OverlayOp::Open {
                overlay: Overlay::Palette,
            },
        }],
    );
    rt.frame(0.0);
    assert_eq!(app(&rt).state().overlay, Some(Overlay::Palette));
    assert_eq!(editing_of(&rt), None, "the blur ended the edit");
    let ops = sent_ops(&rt);
    assert_eq!(
        ops.len(),
        1,
        "the draft was committed once, not lost: {ops:?}"
    );
    assert!(
        matches!(&ops[0], Command::UpdateNode { .. }),
        "the commit is one update of the node: {ops:?}"
    );
    let ctrl = Mods {
        ctrl: true,
        cmd: true,
        ..Mods::default()
    };
    rt.key_with(
        KeyEvent {
            key: Key::Command('k'),
            mods: ctrl,
        },
        PhysicalKeyCode::KeyK,
        None,
    );
    rt.frame(0.0);
    assert_eq!(app(&rt).state().overlay, None, "the palette key closed it");
}
