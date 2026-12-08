//! The element tree goldens of the panel (E8.3.4): every state the web copy's sections have in this slice, in both themes, byte stable
//! across two runs (asserted). `MELDFRAME_UPDATE_GOLDEN=1` writes them and the diff is read.
//!
//! What a golden proves: the structure, the keys, the names and roles, the rectangles, the fills, borders and inks of each element
//! and the accessibility tree. What it does not: how a focus ring or a dimmed (disabled) control looks, because the ring is an
//! outline and the dimming a layer opacity and neither is in the dump (`tests/pixels.rs` reads those in the pixels).

mod common;

use common::{
    FILE, GRID_FILE, click, golden, nodes, variables_removed, window, window_bound, window_laid,
    window_set, window_shadowed, window_styled,
};
use meldframe_app_model::{Action, BindField, FillKind, Property};
use meldframe_protocol::Node;

fn file() -> Vec<Node> {
    nodes(FILE)
}

#[test]
fn a_rectangle_has_position_and_size() {
    golden("rect", &|t| window(file(), &["r1"], t));
}

#[test]
fn a_frame_with_a_row_layout_has_mixed_padding_and_the_other_choices() {
    golden("frame-row", &|t| window(file(), &["row"], t));
}

#[test]
fn a_frame_with_one_padding_for_all_sides_shows_it_and_no_mixed_placeholder() {
    golden("frame-even", &|t| window(file(), &["even"], t));
}

#[test]
fn a_child_of_the_flow_has_its_position_locked_and_a_note_on_the_hug() {
    golden("flow-child", &|t| window_laid(file(), &["kid"], t));
}

#[test]
fn nothing_selected_and_several_selected_say_so() {
    golden("none", &|t| window(file(), &[], t));
    golden("several", &|t| window(file(), &["r1", "t1"], t));
}

#[test]
fn bound_fields_show_the_chip_of_the_variable_and_a_frame_that_clips_has_the_switch_on() {
    golden("bound", &|t| {
        window_bound(
            file(),
            &["r1"],
            t,
            &[
                ("r1", BindField::Opacity, "fade"),
                ("r1", BindField::Radius, "round"),
            ],
        )
    });
    golden("bound-removed", &|t| {
        let mut rt = window_bound(file(), &["r1"], t, &[("r1", BindField::Opacity, "fade")]);
        variables_removed(&mut rt);
        rt
    });
    golden("frame-clip", &|t| window(file_clip(), &["clip"], t));
}

fn file_clip() -> Vec<Node> {
    nodes(
        r##"[{"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560},
        {"id": "clip", "type": "frame", "name": "Clip", "parentId": "root", "x": 0, "y": 0, "w": 100, "h": 100, "clip": true, "opacity": 0.25, "radius": 12}]"##,
    )
}

#[test]
fn a_styled_text_and_a_rectangle_with_a_border_have_their_text_style_and_border_position() {
    golden("text-style", &|t| window_styled("t1", t));
    golden("text-weight-menu", &|t| {
        let mut rt = window_styled("t1", t);
        click(&mut rt, "prop-fontWeight");
        rt
    });
    golden("bordered", &|t| window_styled("r1", t));
}

#[test]
fn shadows_are_a_block_each_and_the_add_button_is_disabled_at_the_limit() {
    golden("shadows", &|t| window_shadowed(2, t));
    golden("shadows-max", &|t| window_shadowed(4, t));
}

#[test]
fn the_fill_of_each_type_a_bound_fill_and_a_gradient_at_its_limits() {
    let set =
        |select: &'static str, props: Vec<Property>| move |t| window_set(select, t, props.clone());
    golden(
        "fill-linear",
        &set("r1", vec![Property::FillType(FillKind::Linear)]),
    );
    golden(
        "fill-radial",
        &set("r1", vec![Property::FillType(FillKind::Radial)]),
    );
    golden(
        "fill-none",
        &set("r1", vec![Property::FillType(FillKind::None)]),
    );
    golden(
        "fill-stops-max",
        &set("r1", {
            let mut v = vec![Property::FillType(FillKind::Linear)];
            v.extend((2..8).map(|_| Property::AddGradientStop {}));
            v
        }),
    );
    golden("fill-bound", &|t| {
        window_bound(file(), &["r1"], t, &[("r1", BindField::Fill, "bg")])
    });
}

#[test]
fn the_bind_picker_is_open_with_its_rows_with_no_match_and_in_a_file_with_no_variables() {
    let open = |t, field| {
        let mut rt = window_bound(file(), &["r1"], t, &[]);
        common::act(
            &mut rt,
            Action::OpenPicker {
                id: "r1".into(),
                field,
            },
        );
        rt
    };
    golden("bind-picker", &|t| open(t, BindField::Opacity));
    golden("bind-picker-no-match", &|t| {
        let mut rt = open(t, BindField::Radius);
        common::act(
            &mut rt,
            Action::SetPickerQuery {
                query: "zzz".into(),
            },
        );
        rt
    });
    golden("bind-picker-none", &|t| {
        let mut rt = window(file(), &["r1"], t);
        common::act(
            &mut rt,
            Action::OpenPicker {
                id: "r1".into(),
                field: BindField::Fill,
            },
        );
        rt
    });
}

#[test]
fn the_image_picker_loading_with_tiles_failed_and_empty_and_the_fill_it_makes() {
    use common::{act, window_images};
    let opened = |t| {
        let mut rt = window(file(), &["r1"], t);
        click(&mut rt, "prop-fill-type-image");
        rt
    };
    golden("image-picker-loading", &|t| opened(t));
    golden("image-picker", &|t| window_images(t, 7, true));
    golden("image-picker-failed", &|t| {
        let mut rt = opened(t);
        let request = rt.state.app.state().assets.request;
        act(
            &mut rt,
            Action::AssetsRequestFailed {
                request,
                code: "unavailable".into(),
            },
        );
        rt
    });
    golden("image-picker-empty", &|t| window_images(t, 0, false));
    golden("image-fill", &|t| {
        let mut rt = window_images(t, 7, false);
        click(&mut rt, "image-tile-3");
        rt
    });
}

#[test]
fn a_grid_frame_shows_its_tracks_and_the_fourth_direction_in_both_themes() {
    golden("grid-frame", &|t| window(nodes(GRID_FILE), &["cards"], t));
    golden("grid-bare", &|t| window(nodes(GRID_FILE), &["bare"], t));
    golden("grid-between", &|t| {
        window(nodes(GRID_FILE), &["between"], t)
    });
}

#[test]
fn a_child_of_a_grid_has_the_cell_group_and_the_notes_of_the_app_layer() {
    golden("grid-cell-auto", &|t| window(nodes(GRID_FILE), &["kid"], t));
    golden("grid-cell-placed", &|t| {
        window(nodes(GRID_FILE), &["placed"], t)
    });
    golden("grid-cell-hug-note", &|t| {
        window(nodes(GRID_FILE), &["stretch"], t)
    });
    golden("grid-cell-stray", &|t| {
        window(nodes(GRID_FILE), &["stray"], t)
    });
}
