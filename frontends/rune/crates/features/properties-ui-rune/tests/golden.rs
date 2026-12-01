//! The element tree goldens of the panel (E8.3.4): every state the web copy's sections have in this slice, in both themes, byte stable
//! across two runs (asserted). `MELDFRAME_UPDATE_GOLDEN=1` writes them and the diff is read.
//!
//! What a golden proves: the structure, the keys, the names and roles, the rectangles, the fills, borders and inks of each element
//! and the accessibility tree. What it does not: how a focus ring or a dimmed (disabled) control looks, because the ring is an
//! outline and the dimming a layer opacity and neither is in the dump (`tests/pixels.rs` reads those in the pixels).

mod common;

use common::{FILE, golden, nodes};
use meldframe_protocol::Node;

fn file() -> Vec<Node> {
    nodes(FILE)
}

#[test]
fn a_rectangle_has_position_and_size() {
    golden("rect", &file, &["r1"], false);
}

#[test]
fn a_frame_with_a_row_layout_has_mixed_padding_and_the_other_choices() {
    golden("frame-row", &file, &["row"], false);
}

#[test]
fn a_frame_with_one_padding_for_all_sides_shows_it_and_no_mixed_placeholder() {
    golden("frame-even", &file, &["even"], false);
}

#[test]
fn a_child_of_the_flow_has_its_position_locked_and_a_note_on_the_hug() {
    golden("flow-child", &file, &["kid"], true);
}

#[test]
fn nothing_selected_and_several_selected_say_so() {
    golden("none", &file, &[], false);
    golden("several", &file, &["r1", "t1"], false);
}
