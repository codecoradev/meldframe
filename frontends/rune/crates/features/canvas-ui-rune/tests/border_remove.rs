//! The canvas after Remove border (E8.3.12, the canvas half of `packages/web-panels/scripts/border-remove-e2e.mjs`): a node with a
//! border draws it, and the same node after the app layer set its border width to 0 (what the button's press comes to) draws none,
//! and the colour and position the node keeps are not drawn. The first test reads the strokes the painter hands to Rune and runs
//! everywhere; the second reads the pixels of Rune's headless render and needs SwiftShader's Vulkan (`VK_ICD_FILENAMES`), so it prints
//! SKIPPED where none is named. The button, the op and the undo are `apps/desktop/tests/parity_border.rs`.

use canvas_ui_rune::{LoadedAssets, paint};
use meldframe_app::{Action, Property};
use rune::shape::Op;
use std::rc::Rc;

#[allow(dead_code)]
mod common;
use common::{Mini, app_of, mini, near, render, software_adapter};

/// A grey rectangle at 100, 100 with a blue border 4 wide centred on its edge, so the band is 98 to 102 across the left edge
/// (`scenes/border_remove.json`: the scenes are files, not colour literals in Rust).
const NODES: &str = include_str!("scenes/border_remove.json");
const WHITE: [u8; 3] = [255, 255, 255];
const GREY: [u8; 3] = [200, 200, 200];
const BLUE: [u8; 3] = [0, 0, 255];

fn remove(app: &mut meldframe_app::App) {
    app.dispatch(Action::SetProperty {
        id: "b".into(),
        property: Property::BorderWidth(0.0),
    });
}

fn strokes(app: &meldframe_app::App) -> usize {
    paint(&app.scene())
        .ops
        .iter()
        .filter(|op| matches!(op, Op::Stroke { .. }))
        .count()
}

fn scene(removed: bool) -> impl Fn() -> Mini {
    let make = mini(NODES, Rc::new(LoadedAssets::default()));
    move || {
        let mut state = make();
        if removed {
            remove(&mut state.app);
        }
        state
    }
}

#[test]
fn the_painter_hands_over_one_border_and_none_once_its_width_is_0() {
    let mut app = app_of(NODES);
    assert_eq!(strokes(&app), 1);
    remove(&mut app);
    assert_eq!(
        strokes(&app),
        0,
        "a border of width 0 is not drawn, whatever its colour"
    );
}

#[test]
fn the_border_is_blue_on_both_sides_of_the_edge_and_after_the_removal_the_edge_is_the_fill_and_the_page()
 {
    if !software_adapter() {
        return;
    }
    let with = render(scene(false), "border-kept");
    for (what, at, want) in [
        ("outside the edge", (99, 130), BLUE),
        ("inside the edge", (101, 130), BLUE),
    ] {
        let got = with.at(at.0, at.1);
        assert!(
            near(got, want, 12),
            "{what} at {at:?} is {got:?}, want {want:?}"
        );
    }
    let without = render(scene(true), "border-removed");
    for (what, at, want) in [
        ("outside the edge", (99, 130), WHITE),
        ("inside the edge", (101, 130), GREY),
    ] {
        let got = without.at(at.0, at.1);
        assert!(
            near(got, want, 12),
            "{what} at {at:?} is {got:?}, want {want:?}"
        );
    }
}
