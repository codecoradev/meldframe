//! The dialog in windows shorter than its natural height: the footer (Close, Copy, Save, the review note and the line the last copy
//! said) stays on screen, and the body, which holds the preview and the report, takes what is left and scrolls. The heights are the
//! ones this runtime measures (headless, the Rune runtime's own text system: a window with another font may differ by a few points).

mod common;

use common::dialogs::{file, loaded};
use common::live::*;
use common::*;
use meldframe_io_core::Saved;
use meldframe_ui_rune::bound::Theme;
use rune::ElementInfo;

/// A dialog open on the file of the tests in a window `height` points high and 560 wide, with the review note shown (the count is not
/// known yet), which is the dialog's highest state.
fn in_window(height: f32) -> LiveRt {
    let mut rt = live_sized(
        Theme::Dark,
        file(),
        memory(Ok(()), Ok(Saved::Done)),
        (560.0, height),
    );
    select(&mut rt, &["f1"]);
    press(&mut rt, "export-html");
    rest(&mut rt);
    rt
}

#[test]
fn the_footer_stays_inside_a_window_650_points_high_and_down_to_340_on_both_tabs() {
    // The buttons of the footer of each tab, the dialog's rect being the panel's contents: every one is present, and inside it on both
    // axes (the PNG tab's Close once hung out of the left side of the dialog, which only the horizontal check sees).
    let footers = [
        ("tab-html", ["export-close", "export-copy", "export-save"]),
        ("tab-png", ["export-close", "export-dialog-png", "close"]),
    ];
    for height in [650.0_f32, 450.0, 340.0] {
        let mut rt = in_window(height);
        for (tab, keys) in footers {
            press(&mut rt, tab);
            rest(&mut rt);
            let [dx, _, dw, _] = rect(&rt, "export-dialog");
            for key in keys {
                let e = element(&rt, key)
                    .unwrap_or_else(|| panic!("{key} is missing on {tab} at {height}"));
                let [x, y, w, h] = e.rect;
                assert!(
                    y >= 0.0 && y + h <= height,
                    "{key} on {tab} in a window {height} high is at {y} + {h}"
                );
                assert!(
                    x >= dx && x + w <= dx + dw,
                    "{key} on {tab} at {height}: x {x} + {w} is outside the dialog's {dx} + {dw}"
                );
            }
        }
    }
}

/// What `dialog.rs` says about the heights: 706 with the review note, 627 without it, both when the window is high enough; shorter
/// windows clamp the dialog to the window less the 16 points of margin on each side, and the body gives way.
#[test]
fn the_dialog_is_706_points_high_with_the_review_note_627_without_and_clamps_to_the_window_when_shorter()
 {
    let mut rt = in_window(900.0);
    assert_eq!(rect(&rt, "export-dialog")[3], 706.0);
    assert_eq!(rect(&rt, "export-body")[3], 400.0, "the body's own ceiling");
    tell(&mut rt, loaded(0));
    rest(&mut rt);
    assert!(element(&rt, "export-review").is_none());
    assert_eq!(rect(&rt, "export-dialog")[3], 627.0);
    // A window of 650: the dialog is the window less the margin (618), and the body is what is left of it.
    let rt = in_window(650.0);
    let [_, y, _, h] = rect(&rt, "export-dialog");
    assert_eq!((y, h), (16.0, 618.0));
    assert_eq!(rect(&rt, "export-body")[3], 312.0);
}

/// On the PNG tab the footer's buttons are inside the panel, so a press on Close's centre closes the dialog through the button, and a
/// press one point inside the left edge of Close or of Export as PNG is a press on the button (it shows the press) at a point that is
/// inside the panel, not on the scrim around it. (The runtime also delivers a press to a button that hangs out of the panel, as Close
/// did, so it is the position of the point that tells the two apart, not what the press does.)
#[test]
fn on_the_png_tab_a_press_at_the_edge_of_close_or_of_export_lands_on_the_button_not_the_scrim() {
    let edge = |rt: &mut LiveRt, key: &str| {
        let [x, y, _, h] = rect(rt, key);
        let [dx, _, dw, _] = rect(rt, "export-dialog");
        assert!(
            x + 1.0 >= dx && x + 1.0 < dx + dw,
            "{key}'s left edge at {x} is not inside the panel {dx} + {dw}: a press there is the scrim's"
        );
        rt.pointer_down(x + 1.0, y + h / 2.0);
        // Before the release: the button under the pointer is the one that shows the press.
        rt.frame(1.0 / 60.0);
        let pressed = element(rt, key).map_or(0.0, |e| e.press);
        rt.pointer_up(x + 1.0, y + h / 2.0);
        settle(rt);
        pressed
    };
    let png_tab = || {
        let mut rt = in_window(900.0);
        press(&mut rt, "tab-png");
        rest(&mut rt);
        rt
    };
    let mut rt = png_tab();
    assert!(edge(&mut rt, "export-close") > 0.0, "Close shows the press");
    assert!(rt.state.app.state().export.dialog.is_none());
    assert!(
        rt.state.sent.iter().any(|s| s.contains("CloseExport")),
        "{:?}",
        rt.state.sent
    );

    let mut rt = png_tab();
    assert!(
        edge(&mut rt, "export-dialog-png") > 0.0,
        "Export shows the press"
    );
    assert!(
        rt.state.sent.iter().any(|s| s.contains("Export")),
        "Export as PNG was pressed: {:?}",
        rt.state.sent
    );

    // The centre of Close, the way a person presses it.
    let mut rt = png_tab();
    press(&mut rt, "export-close");
    assert!(rt.state.app.state().export.dialog.is_none());
}

/// The first line of the preview, as an element: its box and the part of it the clips of its ancestors leave in view.
fn first_line(rt: &LiveRt) -> ElementInfo {
    let all = rt.elements();
    let code = all
        .iter()
        .position(|e| e.key.as_deref() == Some("export-code"))
        .expect("the preview");
    // Under the preview: the column of lines, a row, the number, the line.
    let lines = all
        .iter()
        .position(|e| e.parent == Some(code))
        .expect("the lines");
    let row = all
        .iter()
        .position(|e| e.parent == Some(lines))
        .expect("the first row");
    all.iter()
        .find(|e| e.parent == Some(row) && e.text.as_deref().is_some_and(|t| t.starts_with('<')))
        .expect("the first line")
        .clone()
}

/// What the body reaches by scrolling: the most of the preview (its box, in points) and of its first line that is in view at once, as
/// the wheel moves the body down in steps from the top. The pointer rests on the Style row, which is not a scroll of its own.
fn reach(rt: &mut LiveRt) -> (f32, f32) {
    let [x, y, w, _] = rect(rt, "export-body");
    let (mut preview, mut line) = (0.0_f32, 0.0_f32);
    for _ in 0..24 {
        rt.pointer_move(x + w / 2.0, y + 1.0);
        rt.frame(1.0 / 60.0);
        rt.wheel(x + w / 2.0, y + 1.0, -20.0);
        settle(rt);
        preview = preview.max(element(rt, "export-code").unwrap().visible[3]);
        line = line.max(first_line(rt).visible[3]);
    }
    (preview, line)
}

/// The preview is below the Style row and the file switch, so in a short window it is out of view until the body is scrolled. The
/// body has a vertical scroll axis in every window, and the wheel brings the preview, and its first line, into view: all of it at 650 (the
/// body is 312 high, the preview 288), 112 points of it at 450 (the body is 112 high) and, at 340, nothing a person could read (the
/// body is 2 high).
#[test]
fn the_body_scrolls_so_the_preview_can_be_reached_at_650_and_450_and_not_at_340() {
    for (height, body_height, before) in [(650.0_f32, 312.0_f32, 187.0_f32), (450.0, 112.0, 0.0)] {
        let mut rt = in_window(height);
        let body = element(&rt, "export-body").unwrap();
        assert_eq!(body.rect[3], body_height, "the body at {height}");
        assert!(
            body.scroll_axes[1],
            "the body scrolls vertically at {height}"
        );
        let seen = element(&rt, "export-code").unwrap().visible[3];
        assert_eq!(
            seen, before,
            "before a scroll, of the preview in view at {height}"
        );
        assert_eq!(first_line(&rt).visible[3] > 0.0, height == 650.0);
        let (preview, line) = reach(&mut rt);
        assert!(line > 0.0, "the first line comes into view at {height}");
        assert!(
            preview > seen,
            "scrolling shows more of the preview at {height}"
        );
        if height == 650.0 {
            assert_eq!(preview, 288.0, "all of the preview at 650");
        } else {
            assert_eq!(preview, 112.0, "the body's whole height at 450");
        }
    }
    let mut rt = in_window(340.0);
    assert_eq!(rect(&rt, "export-body")[3], 2.0);
    let (preview, line) = reach(&mut rt);
    assert!(
        preview <= 2.0 && line <= 2.0,
        "{preview} {line}: nothing readable at 340"
    );
}
