//! The editor through the editor root's window, the keys, the server's answers, the palette and a capture (E8.3.12, the Rune
//! counterpart of the second half of `packages/web-e2e/scripts/editor-e2e.mjs`): plain keys against the focus, Enter on a focused tool
//! button, a delete the server refuses (put back and said in the toast), another actor's change and the actor on its row, a frame
//! preset and the Variant entry of the palette, and a capture request. The canvas and the cards are `parity_editor.rs`. Headless on
//! Linux with the real app layer: no server (the answers of the server are handed to the app layer as the shell would hand them), no
//! GPU, no macOS window, no Chromium.

use meldframe_app::{Action, Direction, Effect, Frame, Overlay, Tool, Wire};
use rune::Key;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

#[allow(dead_code)]
mod common;
use common::design::*;
use common::editor::*;
use common::parity::*;

/// The clock of the toast test, which only that test moves.
static TOAST_NOW: AtomicU64 = AtomicU64::new(1_000);

fn toast_clock() -> u64 {
    TOAST_NOW.load(Ordering::SeqCst)
}

// ---- the keys against the focus ----------------------------------------------------------------------------------------------

#[test]
fn plain_keys_stay_with_a_field_and_the_palette_and_work_from_the_canvas() {
    let mut rt = live();
    // A field of a card: a letter is text and Delete is the field's.
    click(&mut rt, "layer-r1");
    enter(&mut rt, "prop-name", "r");
    assert_eq!(tool(&rt), Tool::Select, "typed in a field it is text");
    press(&mut rt, Key::Escape);
    assert!(node(&rt, "r1").is_some());

    // An open palette: typing is its search, and a question mark is text and not the hint.
    palette(&mut rt);
    text(&mut rt, "r");
    text(&mut rt, "?");
    assert_eq!(
        tool(&rt),
        Tool::Select,
        "typing in the palette changed the tool"
    );
    assert_eq!(
        overlay(&rt),
        Some(Overlay::Palette),
        "and the question mark did not open the hint"
    );
    press(&mut rt, Key::Escape);
    assert_eq!(overlay(&rt), None);

    // From the canvas the letter is a command.
    click_world(&mut rt, (700.0, 500.0));
    text(&mut rt, "r");
    assert_eq!(tool(&rt), Tool::Rectangle);
    click(&mut rt, "tool-select");
}

/// The web page keeps a plain key for what has the focus in a card (its layout marks the four cards `data-owns-keys`): `r` on the
/// Variables toggle chooses nothing, Delete on a row of the Layers panel deletes nothing and a question mark opens no sheet, while a
/// combination with Control or Option still goes to the editor. The tool bar is not a card (the web's `layout.test.ts` holds that it
/// carries no mark), so a plain key typed on a tool button is the editor's. The shell says where the focus is (`KeyFocus::Region` for
/// a control in one of the four cards, `Control` for any other) and the app layer's rule decides what the key makes.
#[test]
fn plain_keys_typed_on_a_card_button_or_a_layer_row_stay_with_the_card_where_a_combination_or_a_tool_button_still_reaches_the_editor()
 {
    let mut rt = live();
    tab_to(&mut rt, "toggle-variables");
    text(&mut rt, "r");
    assert_eq!(tool(&rt), Tool::Select, "the letter stayed with the card");
    // Delete, Backspace, an arrow and a question mark on the button of a row of the Layers panel.
    click(&mut rt, "layer-r1");
    assert_eq!(
        focused(&rt).as_deref(),
        Some("pick-r1"),
        "the focus is on the button of the row"
    );
    let at = node(&rt, "r1").expect("the node");
    press(&mut rt, Key::Delete);
    press(&mut rt, Key::Backspace);
    press(&mut rt, Key::Right);
    text(&mut rt, "?");
    assert_eq!(
        node(&rt, "r1").map(|n| (n.x, n.y)),
        Some((at.x, at.y)),
        "Delete, Backspace and an arrow on a row removed and moved nothing"
    );
    assert_eq!(overlay(&rt), None, "and the question mark opened no sheet");
    assert!(ops(&rt).is_empty(), "no op went out: {:?}", ops(&rt));
    // The toggle of the right card, in the card's header.
    tab_to(&mut rt, "right-toggle");
    press(&mut rt, Key::Delete);
    assert!(node(&rt, "r1").is_some(), "Delete on the right toggle");
    // Control and Z is the editor's wherever the focus is: an arrow nudge of the app layer is undone from a card.
    act(
        &mut rt,
        vec![Action::Nudge {
            direction: Direction::Right,
            coarse: true,
        }],
    );
    let moved = node(&rt, "r1").map(|n| n.x);
    assert_ne!(moved, Some(at.x), "the node moved");
    tab_to(&mut rt, "right-toggle");
    undo_key(&mut rt);
    assert_eq!(
        node(&rt, "r1").map(|n| n.x),
        Some(at.x),
        "a combination with Control reached the editor from a card"
    );
    // A tool button is not in a card: the letter is the editor's there, as in the web page.
    tab_to(&mut rt, "tool-select");
    text(&mut rt, "r");
    assert_eq!(tool(&rt), Tool::Rectangle, "a plain key on a tool button");
    click(&mut rt, "tool-select");
}

#[test]
fn enter_on_a_focused_tool_button_presses_it_and_starts_no_text_edit_and_from_the_canvas_it_edits_the_text()
 {
    let mut rt = live();
    click_world(&mut rt, (450.0, 25.0));
    assert_eq!(selection(&rt), ["t1"]);
    tab_to(&mut rt, "tool-rectangle");
    press(&mut rt, Key::Enter);
    assert_eq!(tool(&rt), Tool::Rectangle, "the button was pressed");
    assert!(
        rt.state.app().state().text_edit.is_none(),
        "Enter on the button started a text edit"
    );
    click(&mut rt, "tool-select");
    // From the canvas Enter still edits the selected text.
    click_world(&mut rt, (450.0, 25.0));
    press(&mut rt, Key::Enter);
    let edit = rt
        .state
        .app()
        .state()
        .text_edit
        .as_ref()
        .map(|e| e.id.clone());
    assert_eq!(edit.as_deref(), Some("t1"));
    press(&mut rt, Key::Escape);
    assert!(rt.state.app().state().text_edit.is_none());
}

// ---- the server's answers, handed to the app layer ---------------------------------------------------------------------------

#[test]
fn a_delete_the_server_refuses_is_put_back_and_said_in_a_toast_that_goes_by_itself() {
    TOAST_NOW.store(1_000, Ordering::SeqCst);
    let mut rt = live_with(toast_clock);
    click(&mut rt, "layer-root");
    // A frame with content deleted on its own: the op goes out, and the answer is a refusal that needs the owner.
    act(
        &mut rt,
        vec![Action::Delete {
            ids: vec!["root".into()],
        }],
    );
    assert!(
        node(&rt, "root").is_none(),
        "the app layer shows the delete before the server answers"
    );
    let key = rt
        .state
        .outbox()
        .iter()
        .rev()
        .find_map(|e| match e {
            Effect::SendOps { ops } => ops.last().map(|o| o.key.clone()),
            _ => None,
        })
        .expect("the delete is an op for the server");
    act(
        &mut rt,
        vec![Action::Wire {
            wire: Wire::OpRefused {
                now_ms: 1_000,
                key,
                status: 403,
                body: json!({"error": {"code": "approval_required", "message": "m", "retryable": false}})
                    .to_string(),
            },
        }],
    );
    assert!(node(&rt, "root").is_some(), "the frame is still there");
    assert!(node(&rt, "r1").is_some(), "and its content");
    assert_eq!(
        rt.state.toast_text().as_deref(),
        Some("This delete needs the owner's approval and was not done.")
    );
    // The notice goes by itself.
    let up = meldframe_ui_rune::bound::duration_of(meldframe_ui_rune::bound::duration::NOTICE)
        .as_millis() as u64;
    TOAST_NOW.store(1_000 + up, Ordering::SeqCst);
    settle(&mut rt);
    assert_eq!(rt.state.toast_text(), None);
}

#[test]
fn a_change_by_another_actor_is_drawn_at_once_and_its_row_carries_the_actor_where_ours_carries_none()
 {
    let mut rt = live();
    act(
        &mut rt,
        vec![Action::Frame {
            now_ms: 1,
            frame: Frame::Event {
                seq: 1,
                actor: "agent:scout".into(),
                key: Some("scout:1".into()),
                command: command(
                    json!({"type": "addNode", "node": {"id": "other", "name": "From the agent", "type": "rect",
                    "parentId": "root", "x": 5, "y": 5, "w": 40, "h": 30, "fill": "#00aa88"}}),
                ),
            },
        }],
    );
    assert!(node(&rt, "other").is_some(), "the node is in the file");
    assert!(
        element(&rt, "layer-other").is_some(),
        "and in the Layers panel"
    );
    let name = must(&rt, "actor-name-other");
    assert_eq!(name.text.as_deref().map(str::trim), Some("scout"));
    assert!(
        element(&rt, "actor-r1").is_none(),
        "a node nobody else changed has no label"
    );
}

// ---- the palette --------------------------------------------------------------------------------------------------------------

#[test]
fn a_frame_preset_makes_a_top_level_frame_of_its_size_and_name_and_selects_it() {
    let mut rt = live();
    let known = ids(&rt);
    palette(&mut rt);
    for c in "new frame mobile".chars() {
        text(&mut rt, &c.to_string());
    }
    press(&mut rt, Key::Enter);
    let new = made(&rt, &known);
    assert_eq!(new.len(), 1, "one frame");
    let n = &new[0];
    assert_eq!(n.name, "Mobile");
    assert_eq!(n.parent_id, None, "top level");
    assert_eq!((n.w, n.h), (390.0, 844.0));
    assert_eq!(
        selection(&rt),
        std::slice::from_ref(&n.id),
        "and it is selected"
    );
    assert!(
        element(&rt, &format!("layer-{}", n.id)).is_some(),
        "listed in the Layers panel"
    );
}

#[test]
fn the_variant_entry_copies_the_selected_frame_beside_it_names_it_and_selects_the_copy() {
    let mut rt = live();
    click(&mut rt, "layer-root");
    let from = node(&rt, "root").expect("the frame");
    let known = ids(&rt);
    palette(&mut rt);
    for c in "variant".chars() {
        text(&mut rt, &c.to_string());
    }
    press(&mut rt, Key::Enter);
    let new = made(&rt, &known);
    let copy = new
        .iter()
        .find(|n| n.name == "Page variant")
        .unwrap_or_else(|| panic!("the copy is named after the frame: {new:?}"));
    assert_eq!(copy.parent_id, from.parent_id);
    assert!(
        copy.x >= from.x + from.w + 40.0 - 0.5,
        "the copy lies right of the original: {} against {}",
        copy.x,
        from.x + from.w
    );
    assert_eq!(copy.y, from.y);
    assert_eq!(
        selection(&rt),
        std::slice::from_ref(&copy.id),
        "the copy is selected"
    );
    assert_eq!(
        new.len(),
        4,
        "the frame and its three children, copied: {new:?}"
    );
}

// ---- an agent's capture -------------------------------------------------------------------------------------------------------

#[test]
fn a_capture_request_for_a_node_that_is_not_there_is_failed_by_the_app_layer_and_one_for_a_frame_asks_for_a_drawing()
 {
    let mut rt = live();
    let asked = |node: &str| {
        json!({"type": "captureRequest", "requestId": "cap_1", "room": "file_1", "scale": 1.0, "nodeId": node,
            "maxPixels": 16_777_216u64, "minSeq": 0, "uploadToken": "0123456789abcdef0123", "timeoutMs": 20_000})
        .to_string()
    };
    let before = rt.state.outbox().len();
    act(
        &mut rt,
        vec![Action::Wire {
            wire: Wire::Capture {
                now_ms: 1_000,
                text: asked("no_such_node").into(),
            },
        }],
    );
    let effects: Vec<Value> = rt.state.outbox()[before..]
        .iter()
        .map(|e| serde_json::to_value(e).expect("data"))
        .collect();
    assert!(
        effects.iter().any(|e| e["type"] == "failCapture"
            && e["code"] == "node_not_found"
            && e["requestId"] == "cap_1"),
        "{effects:?}"
    );
    let before = rt.state.outbox().len();
    act(
        &mut rt,
        vec![Action::Wire {
            wire: Wire::Capture {
                now_ms: 1_000,
                text: asked("root").into(),
            },
        }],
    );
    let effects: Vec<Value> = rt.state.outbox()[before..]
        .iter()
        .map(|e| serde_json::to_value(e).expect("data"))
        .collect();
    assert!(
        effects.iter().any(|e| e["type"] == "raster"),
        "the app asks the shell to draw the frame: {effects:?}"
    );
    assert!(
        effects.iter().all(|e| e["type"] != "failCapture"),
        "{effects:?}"
    );
}
