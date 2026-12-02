//! The states of the section the web copy has, each a window over the real app layer, as `(name, window)` in one theme.

use super::live::*;
use super::press;
use meldframe_ui_rune::bound::Theme;

fn file() -> Vec<meldframe_protocol::Node> {
    vec![frame("f1", "Landing", 600.0, 400.0), card("r1", "f1")]
}

/// The window of a frame selected in `nodes` with the scale buttons pressed in order.
fn shown(theme: Theme, nodes: Vec<meldframe_protocol::Node>, id: &str, scales: &[&str]) -> LiveRt {
    let mut rt = live(theme, nodes);
    select(&mut rt, &[id]);
    for s in scales {
        press(&mut rt, &format!("export-scale-{s}"));
    }
    rt
}

pub fn states(theme: Theme) -> Vec<(String, LiveRt)> {
    let name = |n: &str| format!("section-{n}.{}", theme.name());
    vec![
        (name("ready"), shown(theme, file(), "f1", &[])),
        (name("scale-2x"), shown(theme, file(), "f1", &["2"])),
        (
            name("too-large"),
            shown(
                theme,
                vec![frame("big", "Wide", 1440.0, 900.0)],
                "big",
                &["4"],
            ),
        ),
        (
            name("no-scale-fits"),
            shown(
                theme,
                vec![frame("huge", "Huge", 9000.0, 9000.0)],
                "huge",
                &["0.5"],
            ),
        ),
    ]
}
