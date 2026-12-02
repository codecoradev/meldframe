//! The element tree of the window for each state of the field, in both themes, as goldens (`tests/golden/<state>.<theme>.json`,
//! `meldframe-kit/1`: the elements with their rectangle, fill, border and ink, and the accessibility tree), byte stable across two
//! runs (no state with a hidden character: a golden would hold it raw; `paste.rs` and `names.rs` hold those). A golden says where each part is, in what colour and with which name; it does not say how the caret, the selection or the focus
//! ring look (those are pixels, which no test here reads).

mod common;

use common::*;
use meldframe_app::{Action, CameraOp};
use meldframe_camera::Point;
use meldframe_ui_rune::bound::Theme;
use rune::Ime;

fn name(state: &str, theme: Theme) -> String {
    format!(
        "{state}.{}",
        if theme == Theme::Dark {
            "dark"
        } else {
            "light"
        }
    )
}

/// Each state of the field: its name, and the window in it.
fn states(theme: Theme) -> Vec<(String, Rt)> {
    let mut one_line = window(theme);
    begin(&mut one_line, "t1");

    // A node 80 wide with a text that wraps to several lines: the field is as wide as the node and as tall as the text.
    let mut nodes = nodes();
    nodes[1].w = 80.0;
    nodes[1].text = "A text that wraps onto several lines".into();
    let mut wrapped = window_on(theme, nodes);
    begin(&mut wrapped, "t1");

    let mut zoomed = window(theme);
    begin(&mut zoomed, "t1");
    act(
        &mut zoomed,
        Action::Camera {
            op: CameraOp::ZoomAt {
                factor: 2.0,
                at: Point { x: 0.0, y: 0.0 },
            },
        },
    );

    let mut composing = window(theme);
    begin(&mut composing, "t1");
    composing.ime(Ime::Preedit("にほ".into(), Some((0, 6)), Vec::new()));
    settle(&mut composing);

    vec![
        (name("one-line", theme), one_line),
        (name("wrapped", theme), wrapped),
        (name("zoomed", theme), zoomed),
        (name("composing", theme), composing),
    ]
}

#[test]
fn each_state_in_both_themes_is_its_golden_and_the_same_bytes_twice() {
    for _ in 0..2 {
        for theme in Theme::ALL {
            for (name, rt) in states(theme) {
                golden(&name, &rt);
            }
        }
    }
}
