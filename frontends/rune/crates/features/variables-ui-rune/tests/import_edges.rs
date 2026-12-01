//! Edges of the Import variables dialog on the data of the real app layer: every way to close it (Close, Escape, a press on the scrim, the
//! close button of the kit's dialog), the text that Import sends exactly as it was typed, and the limit the help names (the result's, or
//! the app layer's own when there is no result).

mod common;

use common::import::*;
use common::*;
use meldframe_app::Action;
use meldframe_app_model::{AppLimits, VariablesIo};
use meldframe_ui_rune::bound::Theme;
use rune::Key;
use serde_json::json;

fn closes(rt: &Rt) -> usize {
    sent_json(rt)
        .iter()
        .filter(|a| a["type"] == "closeVariablesImport")
        .count()
}

fn click_at(rt: &mut Rt, x: f32, y: f32) {
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

#[test]
fn every_way_to_close_the_dialog_closes_it_once_and_keeps_the_text() {
    type Way = fn(&mut Rt);
    let ways: [(&str, Way); 5] = [
        ("the Close button", |rt| click(rt, "import-close")),
        ("Escape with the focus in the field", |rt| {
            press_key(rt, Key::Escape)
        }),
        ("Escape with the focus on a button", |rt| {
            tab_to_field(rt, "import-text");
            press_key(rt, Key::Tab);
            press_key(rt, Key::Escape);
        }),
        ("a press on the scrim", |rt| click_at(rt, 10.0, 10.0)),
        ("the close button of the kit's dialog", |rt| {
            let path = must(rt, "import-dialog-dialog").path;
            let x = rt
                .elements()
                .into_iter()
                .find(|e| e.path == format!("{path}/header/close"))
                .expect("the close button");
            click_at(rt, x.rect[0] + x.rect[2] / 2.0, x.rect[1] + x.rect[3] / 2.0);
        }),
    ];
    for (name, way) in ways {
        let mut rt = opened();
        paste(&mut rt, CSS);
        rt.state.sent.clear();
        way(&mut rt);
        assert_eq!(closes(&rt), 1, "{name}: one close is asked for");
        assert!(!io(&rt).import_open, "{name}: the app layer closed it");
        assert!(element(&rt, "import").is_none(), "{name}: it is gone");
        act(&mut rt, Action::OpenVariablesImport {});
        assert_eq!(shown(&rt, "import-text"), CSS, "{name}: the text stays");
    }
}

#[test]
fn a_press_inside_the_dialog_does_not_close_it() {
    let mut rt = opened();
    click(&mut rt, "import-text");
    let dialog = must(&rt, "import-dialog-dialog").rect;
    click_at(&mut rt, dialog[0] + 40.0, dialog[1] + 20.0);
    assert_eq!(closes(&rt), 0);
    assert!(io(&rt).import_open);
}

#[test]
fn import_sends_the_text_exactly_as_it_was_typed_with_its_line_breaks_and_spaces() {
    let mut rt = opened();
    let typed = format!("\n\n  {CSS}  \n\n");
    paste(&mut rt, &typed);
    assert_eq!(
        shown(&rt, "import-text"),
        typed,
        "the field holds it as typed"
    );
    click(&mut rt, "import-run");
    assert_eq!(
        sent_json(&rt),
        [json!({"type": "importVariables", "text": typed})],
        "nothing is trimmed on the way to the app layer"
    );
}

/// The limit of the help comes from the result when there is one (`max_variables`) and from the app layer's limits when there is not.
/// The app layer makes both from one constant, so the view is given two different numbers to tell which it reads.
#[test]
fn the_help_names_the_limit_of_the_result_and_the_limits_of_the_app_layer_when_there_is_no_result()
{
    let mut rt = window_with(nodes(FILE), Vec::new(), &[], Theme::Dark);
    widen(&mut rt);
    act(&mut rt, Action::OpenVariablesImport {});
    // A result of a refusal (51 variables) so that the real app layer makes one, then the numbers are changed for the view only.
    paste(
        &mut rt,
        &format!(
            ":root {{ {} }}",
            (0..51)
                .map(|i| format!("--v{i}: {i}px; "))
                .collect::<String>()
        ),
    );
    click(&mut rt, "import-run");
    let mut io = io(&rt).clone();
    assert_eq!(io.import.as_ref().map(|r| r.max_variables), Some(50));
    io.import.as_mut().expect("a result").max_variables = 20;
    let limits = AppLimits {
        import_variables: 70,
        ..AppLimits::default()
    };
    rt.update(|s, _| s.io_override = Some((io.clone(), limits.clone())));
    settle(&mut rt);
    let help = text(&rt, "import-help@1").expect("the second line of the help");
    assert!(help.starts_with("At most 20 variables at a time"), "{help}");
    let said = text(&rt, "import-line@0").expect("the refusal");
    assert!(said.contains("at most 20 at a time"), "{said}");
    // The first count follows the result's number too, and is not a constant.
    assert!(said.contains("more than 20 variables"), "{said}");
    // With no result the app layer's own limit is the one named.
    let none = VariablesIo { import: None, ..io };
    rt.update(|s, _| s.io_override = Some((none, limits)));
    settle(&mut rt);
    let help = text(&rt, "import-help@1").expect("the second line of the help");
    assert!(help.starts_with("At most 70 variables at a time"), "{help}");
}

#[test]
fn import_sends_carriage_returns_exactly_as_the_field_holds_them() {
    // Rune's text edit turns a CRLF that is typed into an LF (the field then shows the LF), so the way a CRLF reaches the field and the
    // app layer is a file read into it, which keeps the text as it is.
    let mut rt = opened();
    let crlf = format!("\r\n{CSS}\r\n\r\n");
    rt.update(|s, _| {
        let ticket = s.ui.begin_choose();
        for a in s.ui.file_read(
            ticket,
            variables_ui_rune::FileRead::Text {
                name: "crlf.css".into(),
                bytes: crlf.len(),
                text: crlf.clone(),
            },
        ) {
            s.dispatch(a);
        }
    });
    settle(&mut rt);
    rt.state.sent.clear();
    click(&mut rt, "import-run");
    assert_eq!(
        sent_json(&rt),
        [json!({"type": "importVariables", "text": crlf})],
        "no carriage return is dropped on the way to the app layer"
    );
}
