//! The dialog in windows shorter than its natural height: the footer (Close, Copy, Save, the review note and the line the last copy
//! said) stays on screen, and the body, which holds the preview and the report, takes what is left and scrolls. The heights are the
//! ones this runtime measures (headless, the Rune runtime's own text system: a window with another font may differ by a few points).

mod common;

use common::dialogs::{file, loaded};
use common::live::*;
use common::*;
use meldframe_io_core::Saved;
use meldframe_ui_rune::bound::Theme;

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
fn the_footer_stays_inside_a_window_650_points_high_and_down_to_340_whatever_the_tab() {
    for height in [650.0_f32, 450.0, 340.0] {
        let mut rt = in_window(height);
        for tab in ["tab-html", "tab-png"] {
            press(&mut rt, tab);
            rest(&mut rt);
            for key in ["export-close", "export-dialog-png"] {
                let Some(e) = element(&rt, key) else { continue };
                let [_, y, _, h] = e.rect;
                assert!(
                    y >= 0.0 && y + h <= height,
                    "{key} on {tab} in a window {height} high is at {y} + {h}"
                );
            }
        }
        press(&mut rt, "tab-html");
        rest(&mut rt);
        for key in ["export-close", "export-copy", "export-save"] {
            let [_, y, _, h] = rect(&rt, key);
            assert!(
                y >= 0.0 && y + h <= height,
                "{key} at {y} + {h} in {height}"
            );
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
