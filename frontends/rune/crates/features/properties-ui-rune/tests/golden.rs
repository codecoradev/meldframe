//! The element tree goldens of the panel (E8.3.4), in both themes, byte stable across two runs (asserted); `MELDFRAME_UPDATE_GOLDEN=1`
//! writes them and the diff is read. A golden proves the structure, keys, names and roles, rectangles, fills and inks, and the
//! accessibility tree; it does not prove a focus ring or a dimmed (disabled) look, which are not in the dump.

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
fn a_child_of_the_flow_has_its_position_locked_a_margin_section_and_a_note() {
    golden("flow-child", &file, &["kid"], true);
}

#[test]
fn nothing_selected_and_several_selected_say_so() {
    golden("none", &file, &[], false);
    golden("several", &file, &["r1", "t1"], false);
}
