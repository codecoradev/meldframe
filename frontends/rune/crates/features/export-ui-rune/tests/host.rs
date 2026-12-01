//! What a host does with the requests of the dialog (`ExportUi::handle`), against the real app layer: the actions it hands the app, the
//! view state it keeps (the tab, the file shown, the line the last copy or save said), and what it asks of the clipboard and the file
//! dialog. The dialog is not drawn in this slice: a request is made as the dialog's controls make it.

mod common;

use common::live::*;
use export_ui_rune::{ExportUi, Io, Out, Shown, Tab};
use meldframe_app::{Action, ExportFormat, RightTab};
use meldframe_io_core::{IoError, NullClipboard, NullFileSave, Saved};
use meldframe_ui_rune::bound::Theme;

fn file() -> Vec<meldframe_protocol::Node> {
    vec![
        frame("f1", "Landing", 600.0, 400.0),
        card("r1", "f1"),
        text_node("t1", "f1", "Hero Title"),
    ]
}

/// A dialog open on `f1`, with the adapters of the test.
fn opened_with(adapters: Adapters) -> LiveRt {
    let mut rt = live_with(Theme::Dark, file(), adapters);
    select(&mut rt, &["f1"]);
    tell(&mut rt, Action::OpenExport {});
    rt
}

fn opened() -> LiveRt {
    opened_with(memory(Ok(()), Ok(Saved::Done)))
}

fn dialog(rt: &LiveRt) -> meldframe_app_model::ExportDialog {
    rt.state
        .app
        .state()
        .export
        .dialog
        .clone()
        .expect("a dialog")
}

fn said(rt: &LiveRt) -> Option<(bool, String)> {
    let frame = dialog(rt).frame;
    rt.state.ui.view_for(&frame).said.map(|s| (s.ok, s.text))
}

#[test]
fn an_action_goes_to_the_app_layer_as_it_is_and_the_view_state_asks_nothing_of_it() {
    let mut rt = opened();
    send(&mut rt, Out::Action(Action::CloseExport {}));
    assert!(rt.state.app.state().export.dialog.is_none());
    let mut rt = opened();
    let before = rt.state.effects.len();
    send(&mut rt, Out::Tab(Tab::Png));
    send(&mut rt, Out::Shown(Shown::Css));
    assert_eq!(
        rt.state.app.state().export.dialog.as_ref().unwrap().format,
        ExportFormat::Tailwind,
        "nothing was asked of the app layer"
    );
    assert_eq!(rt.state.effects.len(), before);
    let view = rt.state.ui.view_for("f1");
    assert_eq!((view.tab, view.shown), (Tab::Png, Shown::Css));
}

#[test]
fn the_style_is_asked_of_the_app_layer_and_shows_the_html_file_again_and_forgets_what_was_said() {
    let mut rt = opened();
    send(&mut rt, Out::Shown(Shown::Css));
    send(&mut rt, Out::Copy);
    assert!(said(&rt).is_some());
    send(&mut rt, Out::Format(ExportFormat::Css));
    assert_eq!(dialog(&rt).format, ExportFormat::Css);
    let view = rt.state.ui.view_for("f1");
    assert_eq!((view.shown, view.said), (Shown::Html, None));
}

#[test]
fn copy_puts_the_file_shown_on_the_clipboard_and_save_hands_the_dialog_its_name_its_type_and_its_bytes()
 {
    let mut rt = opened();
    send(&mut rt, Out::Copy);
    let d = dialog(&rt);
    assert_eq!(copied(&rt), std::slice::from_ref(&d.html), "the whole HTML");
    assert_eq!(said(&rt), Some((true, "Landing.html copied.".to_owned())));
    send(&mut rt, Out::Save);
    assert_eq!(
        saved(&rt),
        [(
            "Landing.html".to_owned(),
            "text/html".to_owned(),
            d.html.clone().into_bytes()
        )]
    );
    assert_eq!(said(&rt), Some((true, "Landing.html saved.".to_owned())));
    // The stylesheet of the Tailwind form is the other file, under the name the HTML links.
    send(&mut rt, Out::Shown(Shown::Css));
    assert_eq!(said(&rt), None, "another file forgets what was said");
    send(&mut rt, Out::Copy);
    send(&mut rt, Out::Save);
    assert_eq!(copied(&rt)[1], d.css);
    assert_eq!(
        saved(&rt)[1],
        (
            "meldframe.css".to_owned(),
            "text/css".to_owned(),
            d.css.into_bytes()
        )
    );
    assert_eq!(said(&rt), Some((true, "meldframe.css saved.".to_owned())));
}

#[test]
fn plain_css_has_one_file_and_it_is_the_html_whatever_the_view_had_chosen() {
    let mut rt = opened();
    send(&mut rt, Out::Shown(Shown::Css));
    // The style changes from elsewhere (the palette): the view still holds the stylesheet, which this form has not.
    tell(
        &mut rt,
        Action::SetExportFormat {
            format: ExportFormat::Css,
        },
    );
    send(&mut rt, Out::Copy);
    assert_eq!(copied(&rt), [dialog(&rt).html]);
    assert_eq!(said(&rt), Some((true, "Landing.html copied.".to_owned())));
}

#[test]
fn a_platform_that_cannot_copy_or_save_is_said_in_words_and_as_a_failure() {
    for (adapters, copy, save) in [
        (
            Adapters::Null,
            "There is no clipboard to copy to.",
            "There is no file dialog to save with.",
        ),
        (
            memory(Err(IoError::Refused), Err(IoError::Refused)),
            "The clipboard did not allow copying.",
            "The file dialog did not allow saving.",
        ),
        (
            memory(Err(IoError::Failed), Err(IoError::Failed)),
            "Copying did not work.",
            "The file could not be saved.",
        ),
    ] {
        let mut rt = opened_with(adapters);
        send(&mut rt, Out::Copy);
        assert_eq!(said(&rt), Some((false, copy.to_owned())));
        send(&mut rt, Out::Save);
        assert_eq!(said(&rt), Some((false, save.to_owned())));
    }
}

#[test]
fn a_save_the_person_cancelled_says_nothing_and_forgets_an_earlier_line() {
    let mut rt = opened_with(memory(Ok(()), Ok(Saved::Cancelled)));
    send(&mut rt, Out::Save);
    assert_eq!(saved(&rt).len(), 1, "the dialog was asked");
    assert_eq!(said(&rt), None);
    send(&mut rt, Out::Copy);
    assert!(said(&rt).is_some());
    send(&mut rt, Out::Save);
    assert_eq!(said(&rt), None);
}

#[test]
fn a_dialog_that_closes_or_moves_to_another_frame_starts_again_the_next_time() {
    let mut rt = live(
        Theme::Dark,
        vec![
            frame("f1", "One", 100.0, 100.0),
            frame("f2", "Two", 100.0, 100.0),
        ],
    );
    select(&mut rt, &["f1"]);
    tell(&mut rt, Action::OpenExport {});
    send(&mut rt, Out::Tab(Tab::Png));
    send(&mut rt, Out::Copy);
    assert_eq!(rt.state.ui.view_for("f1").tab, Tab::Png);
    // It closes and opens for the other frame: nothing of the first one's tab or line is shown.
    tell(&mut rt, Action::CloseExport {});
    select(&mut rt, &["f2"]);
    tell(&mut rt, Action::OpenExport {});
    assert_eq!(rt.state.ui.view_for("f2"), Default::default());
    // And the same frame again after a close: the view is the start, not the last one's.
    send(&mut rt, Out::Tab(Tab::Png));
    tell(&mut rt, Action::CloseExport {});
    tell(&mut rt, Action::OpenExport {});
    assert_eq!(rt.state.ui.view_for("f2").tab, Tab::Html);
    // A host that has not told `sync` yet is drawn the start for another frame, never the first frame's tab.
    send(&mut rt, Out::Tab(Tab::Png));
    assert_eq!(rt.state.ui.view_for("f1").tab, Tab::Html);
}

/// What the app layer does with the actions of a request and of another front end, with no call of `ExportUi::sync` between them: a
/// host that forgot it. Each closing request is handed to `handle` as the dialog's controls make it.
#[test]
fn a_close_through_the_host_starts_the_next_dialog_of_the_same_frame_again_even_without_sync() {
    for closing in [Out::Action(Action::CloseExport {}), Out::Review] {
        let mut rt = opened();
        send(&mut rt, Out::Tab(Tab::Png));
        send(&mut rt, Out::Copy);
        rt.update(|s, _| {
            let dialog = s.app.state().export.dialog.clone();
            let io = Io {
                files: &NullFileSave,
                clipboard: &NullClipboard,
            };
            for a in s.ui.handle(closing, dialog.as_ref(), io) {
                s.app.dispatch(a);
            }
            // The same frame opens again, and `sync` is not called.
            s.app.dispatch(Action::Select {
                ids: vec!["f1".into()],
            });
            s.app.dispatch(Action::OpenExport {});
        });
        assert!(rt.state.app.state().export.dialog.is_some());
        assert_eq!(rt.state.ui.view_for("f1"), Default::default());
    }
}

/// The part that is the host's duty, pinned so the doc stays true: a close that does not go through `handle` (a palette command that
/// dispatches `CloseExport` itself) is forgotten by a `sync` made while the dialog is closed, and by none that comes after the same
/// frame opened again.
#[test]
fn a_close_that_does_not_go_through_handle_is_forgotten_by_a_sync_made_while_it_is_closed_only() {
    let close_and_open = |sync_between: bool| {
        let mut rt = opened();
        send(&mut rt, Out::Tab(Tab::Png));
        rt.update(|s, _| {
            s.app.dispatch(Action::CloseExport {});
            if sync_between {
                s.ui.sync(s.app.state().export.dialog.as_ref());
            }
            s.app.dispatch(Action::OpenExport {});
            s.ui.sync(s.app.state().export.dialog.as_ref());
        });
        assert!(rt.state.app.state().export.dialog.is_some());
        rt.state.ui.view_for("f1").tab
    };
    assert_eq!(close_and_open(true), Tab::Html, "a sync saw the close");
    assert_eq!(
        close_and_open(false),
        Tab::Png,
        "no sync saw it: the same frame, so the view is the last one's"
    );
}

#[test]
fn a_copy_or_a_save_with_no_dialog_is_no_request_and_says_nothing() {
    let mut rt = live(Theme::Dark, file());
    select(&mut rt, &["f1"]);
    send(&mut rt, Out::Copy);
    send(&mut rt, Out::Save);
    assert!(
        copied(&rt).is_empty() && saved(&rt).is_empty(),
        "nothing was asked of the platform"
    );
    assert_eq!(rt.state.ui.view_for("f1").said, None);
}

#[test]
fn review_closes_the_dialog_and_shows_the_activity_tab_of_the_right_card() {
    let mut rt = opened();
    send(&mut rt, Out::Review);
    let st = rt.state.app.state();
    assert!(st.export.dialog.is_none(), "closed");
    assert_eq!(st.right_tab, RightTab::Activity);
    assert!(st.panels.properties, "the right card is open");
}

/// A dialog the app layer could not build: the 15 texts of 20,000 characters are past the 256 KiB the export may make, and `error` says
/// so (the file text is empty).
fn too_large() -> LiveRt {
    let mut nodes = vec![frame("f1", "Huge", 600.0, 400.0)];
    for i in 0..15 {
        let mut t = text_node(&format!("t{i}"), "f1", "Long text");
        t.text = "x".repeat(20_000);
        nodes.push(t);
    }
    let mut rt = live(Theme::Dark, nodes);
    select(&mut rt, &["f1"]);
    tell(&mut rt, Action::OpenExport {});
    rt
}

/// A copy or a save of a dialog that has no file asks nothing of the platform and says nothing: the disabled buttons are not the only
/// guard, because an agent's change can make the file too large between the last draw and the press (the request is made with the
/// dialog the app layer holds now).
#[test]
fn a_copy_or_a_save_of_a_dialog_with_an_error_asks_nothing_of_the_platform_and_says_nothing() {
    let mut rt = too_large();
    let d = dialog(&rt);
    assert!(
        d.error.is_some() && d.html.is_empty(),
        "the fixture has no file"
    );
    send(&mut rt, Out::Copy);
    send(&mut rt, Out::Save);
    assert!(copied(&rt).is_empty(), "nothing reached the clipboard");
    assert!(saved(&rt).is_empty(), "nothing reached the file dialog");
    assert_eq!(said(&rt), None);
    // The same holds for the stylesheet shown, and the guard does not stop a dialog that has a file.
    send(&mut rt, Out::Shown(Shown::Css));
    send(&mut rt, Out::Copy);
    send(&mut rt, Out::Save);
    assert!(copied(&rt).is_empty() && saved(&rt).is_empty());
    assert_eq!(said(&rt), None);
}

/// A dialog that holds an error but whose file text is not empty (what the app layer could build is its own business): the error
/// alone stops the request.
#[test]
fn an_error_stops_a_request_even_when_a_file_text_is_there_and_an_empty_file_stops_it_without_one()
{
    let rt = opened();
    let mut d = dialog(&rt);
    d.error = Some("E_EXPORT_TOO_LARGE".into());
    let io = Io {
        files: &NullFileSave,
        clipboard: &NullClipboard,
    };
    let mut ui = ExportUi::default();
    assert!(ui.handle(Out::Copy, Some(&d), io).is_empty());
    assert_eq!(
        ui.view_for("f1").said,
        None,
        "the null clipboard was not asked: it would have said"
    );
    assert!(ui.handle(Out::Save, Some(&d), io).is_empty());
    assert_eq!(ui.view_for("f1").said, None);
    // No error, and no file text: nothing to copy or save either.
    d.error = None;
    d.html.clear();
    ui.handle(Out::Copy, Some(&d), io);
    ui.handle(Out::Save, Some(&d), io);
    assert_eq!(ui.view_for("f1").said, None);
    // A dialog with a file is asked of the platform (the null adapters say they cannot).
    let d = dialog(&rt);
    ui.handle(Out::Copy, Some(&d), io);
    assert_eq!(
        ui.view_for("f1").said.map(|s| s.text).as_deref(),
        Some("There is no clipboard to copy to.")
    );
}

/// The words say how large it would be and what the limit is.
#[test]
fn a_frame_too_large_for_html_says_how_large_and_what_the_limit_is_and_any_other_error_says_its_code()
 {
    let rt = too_large();
    let mut d = dialog(&rt);
    assert_eq!(
        d.error.as_deref(),
        Some("E_EXPORT_TOO_LARGE"),
        "the fixture is past the limit"
    );
    let counted = d.counted_bytes.expect("the size that was refused");
    let words = export_ui_rune::words::error_text(&d).expect("a reason");
    assert_eq!(
        words,
        format!(
            "This frame is too large to export as HTML: the output would be {} and the limit is 256.0 KiB. Select a smaller frame.",
            export_ui_rune::words::size_text(Some(counted))
        )
    );
    assert!(counted > 256 * 1024 && !words.contains("zero"));
    // The size is not known (the app layer did not say): that is said, and never read as 0 bytes.
    d.counted_bytes = None;
    assert!(
        export_ui_rune::words::error_text(&d)
            .unwrap()
            .contains("the output would be of a size not known and")
    );
    // Another reason keeps its code and does not claim a size.
    d.error = Some("E_NODE_NOT_FOUND".into());
    assert_eq!(
        export_ui_rune::words::error_text(&d).unwrap(),
        "This frame could not be exported (E_NODE_NOT_FOUND)."
    );
    d.error = None;
    assert_eq!(
        export_ui_rune::words::error_text(&d),
        None,
        "no reason when there is a file"
    );
}
