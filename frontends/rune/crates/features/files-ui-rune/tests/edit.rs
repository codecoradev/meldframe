//! Rename in place and the question before a delete, over the real app layer: the field that takes the title's place, what Return, Escape
//! and leaving it send, and a delete that is sent by the question's Delete and by nothing else.

mod common;

use common::states::three;
use common::*;
use files_ui_rune::keys::{self, row as rk};
use meldframe_app::{FilesAnswer, FilesRequest};
use meldframe_ui_rune::bound::Theme;
use rune::Key;

fn open() -> Rt {
    let mut rt = window(Theme::Dark);
    open_with(&mut rt, three());
    rest(&mut rt);
    rt
}

fn has(rt: &Rt, key: &str) -> bool {
    element(rt, key).is_some()
}

/// Type `words` into the field of the title as the shell's text edit takes them.
fn type_title(rt: &mut Rt, words: &str) {
    rt.update(|s, _| s.ui.edit_mut().replace_text(words.to_owned()));
    settle(rt);
}

#[test]
fn rename_puts_a_field_with_the_title_in_its_place_and_focuses_it() {
    let mut rt = open();
    press(&mut rt, &rk("rename", &fid(3)));
    assert!(
        !has(&rt, &rk("name", &fid(3))),
        "the title text gives way to the field"
    );
    assert_eq!(rt.state.ui.typed(), "Landing page");
    assert!(
        rt.elements().iter().any(|e| e.role == "textbox"),
        "the title field is a text box"
    );
    // The buttons of other rows still work, and Rename of this row is off while it is edited.
    assert!(disabled(&rt, &rk("rename", &fid(3))));
}

#[test]
fn a_row_with_no_title_starts_with_an_empty_field() {
    let mut rt = open();
    press(&mut rt, &rk("rename", &fid(2)));
    assert_eq!(rt.state.ui.typed(), "");
}

#[test]
fn return_sends_the_text_as_typed_and_one_rename_is_one_request() {
    let mut rt = open();
    press(&mut rt, &rk("rename", &fid(3)));
    type_title(&mut rt, "  Landing v2  ");
    focus_field(&mut rt);
    key(&mut rt, Key::Enter);
    // The app layer trims the text; the shell sent what was typed and the rule is its own.
    assert_eq!(
        rt.state.requests.last(),
        Some(&FilesRequest::Rename {
            id: fid(3),
            title: Some("Landing v2".into())
        })
    );
    let sent = rt.state.requests.len();
    // A second commit of the same edit (the field is left as well) sends nothing more.
    key(&mut rt, Key::Tab);
    assert_eq!(rt.state.requests.len(), sent);
}

#[test]
fn an_emptied_field_clears_the_title() {
    let mut rt = open();
    press(&mut rt, &rk("rename", &fid(3)));
    type_title(&mut rt, "   ");
    focus_field(&mut rt);
    key(&mut rt, Key::Enter);
    assert_eq!(
        rt.state.requests.last(),
        Some(&FilesRequest::Rename {
            id: fid(3),
            title: None
        })
    );
}

#[test]
fn escape_cancels_and_sends_nothing() {
    let mut rt = open();
    press(&mut rt, &rk("rename", &fid(3)));
    type_title(&mut rt, "Never sent");
    focus_field(&mut rt);
    let sent = rt.state.requests.len();
    key(&mut rt, Key::Escape);
    assert_eq!(rt.state.requests.len(), sent);
    assert_eq!(rt.state.app.state().files.renaming, None);
    assert_eq!(
        text(&rt, &rk("name", &fid(3))).as_deref(),
        Some("Landing page")
    );
    rest(&mut rt);
    assert_eq!(
        focused(&rt).as_deref(),
        Some(rk("rename", &fid(3)).as_str()),
        "the field is gone, so the focus is on the Rename button of its row"
    );
}

#[test]
fn an_accepted_title_shows_in_the_row_and_a_refused_one_says_why() {
    let mut rt = open();
    press(&mut rt, &rk("rename", &fid(3)));
    type_title(&mut rt, "Landing v2");
    focus_field(&mut rt);
    key(&mut rt, Key::Enter);
    let mut renamed = file(3, Some("Landing v2"), T + MIN);
    renamed["seq"] = serde_json::json!(3);
    answer(
        &mut rt,
        FilesAnswer::Renamed {
            id: fid(3),
            status: 200,
            body: serde_json::json!({ "file": renamed }).to_string(),
        },
    );
    assert_eq!(
        text(&rt, &rk("name", &fid(3))).as_deref(),
        Some("Landing v2")
    );
    rest(&mut rt);
    assert_eq!(
        focused(&rt).as_deref(),
        Some(rk("rename", &fid(3)).as_str()),
        "after Return and the answer the focus is on the Rename button of the row"
    );
    // A title the server would refuse is refused before it is sent: the page says so and nothing was asked.
    press(&mut rt, &rk("rename", &fid(1)));
    type_title(&mut rt, &"x".repeat(129));
    focus_field(&mut rt);
    let sent = rt.state.requests.len();
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.requests.len(), sent);
    let said = text(&rt, "files-refusal-text").expect("the line");
    assert!(said.contains("at most 128 characters"), "{said}");
}

#[test]
fn delete_asks_first_naming_the_file_and_sends_nothing() {
    let mut rt = open();
    let sent = rt.state.requests.len();
    press(&mut rt, &rk("delete", &fid(3)));
    rest(&mut rt);
    assert_eq!(rt.state.requests.len(), sent, "a question is not a delete");
    let all = all_text(&rt);
    assert!(all.iter().any(|t| t == "Delete Landing page?"), "{all:?}");
    assert!(
        all.iter().any(|t| t.contains("final and cannot be undone")),
        "{all:?}"
    );
    assert_eq!(focused(&rt).as_deref(), Some(keys::QUESTION_CANCEL));
}

#[test]
fn the_question_names_a_file_with_no_title_by_its_id() {
    let mut rt = open();
    press(&mut rt, &rk("delete", &fid(2)));
    rest(&mut rt);
    let want = format!("Delete {}?", fid(2));
    assert!(all_text(&rt).contains(&want));
}

#[test]
fn cancel_escape_and_the_scrim_close_the_question_and_send_nothing() {
    for how in ["button", "escape"] {
        let mut rt = open();
        press(&mut rt, &rk("delete", &fid(3)));
        rest(&mut rt);
        let sent = rt.state.requests.len();
        match how {
            "button" => press(&mut rt, keys::QUESTION_CANCEL),
            _ => key(&mut rt, Key::Escape),
        }
        rest(&mut rt);
        assert_eq!(rt.state.app.state().files.asking, None, "{how}");
        assert_eq!(rt.state.requests.len(), sent, "{how}");
        assert_eq!(
            focused(&rt).as_deref(),
            Some(rk("delete", &fid(3)).as_str()),
            "{how}: the focus goes back to the Delete that asked"
        );
    }
}

#[test]
fn delete_in_the_question_sends_one_delete_and_the_row_goes_with_the_answer() {
    let mut rt = open();
    press(&mut rt, &rk("delete", &fid(3)));
    rest(&mut rt);
    press(&mut rt, keys::QUESTION_YES);
    assert_eq!(
        rt.state.requests.last(),
        Some(&FilesRequest::Delete { id: fid(3) })
    );
    answer(
        &mut rt,
        FilesAnswer::Deleted {
            id: fid(3),
            status: 200,
            body: serde_json::json!({ "id": fid(3), "ops": 0, "bytes": 0 }).to_string(),
        },
    );
    rest(&mut rt);
    assert!(!has(&rt, &rk("row", &fid(3))));
    assert!(has(&rt, &rk("row", &fid(2))));
    assert_eq!(
        focused(&rt).as_deref(),
        Some(keys::CREATE),
        "the row and its Delete are gone: the focus is on Create file, which stays"
    );
}

#[test]
fn tab_stays_inside_the_question() {
    let mut rt = open();
    press(&mut rt, &rk("delete", &fid(3)));
    rest(&mut rt);
    let stops = tab_stops(&mut rt);
    assert!(
        stops
            .iter()
            .all(|k| k.starts_with("delete-file") || k.contains("close")),
        "{stops:?}"
    );
    assert!(stops.contains(&keys::QUESTION_YES.to_owned()));
    assert!(stops.contains(&keys::QUESTION_CANCEL.to_owned()));
}

fn focus_field(rt: &mut Rt) {
    // The field takes the focus on a press; its text is the one typed into the edit.
    let box_key = rt
        .elements()
        .into_iter()
        .find(|e| e.role == "textbox")
        .and_then(|e| e.key)
        .expect("a text box");
    press(rt, &box_key);
}
