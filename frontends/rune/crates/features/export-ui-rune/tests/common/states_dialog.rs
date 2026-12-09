//! The states of the dialog the web copy has, each a window over the real app layer, as `(name, window)` in one theme: the HTML in the
//! Tailwind form (with its report and the note about a review not known), the stylesheet, plain CSS, a frame too large for HTML, a line
//! the last copy or save said (ok, and a failure), the review note with a count and with none, and the PNG tab ready, too large and
//! with no scale that fits.

use super::live::*;
use super::press;
use meldframe_app::Action;
use meldframe_app_model::{BatchHeader, ReviewState};
use meldframe_io_core::{Copied, MemoryClipboard, MemorySave, Saved};
use meldframe_ui_rune::bound::Theme;

/// The live frame of the server that says how many batches wait for a review.
pub fn unreviewed(count: u32) -> Action {
    Action::Frame {
        now_ms: 1_700_000_000_000,
        frame: meldframe_app::Frame::Batch {
            header: BatchHeader {
                n: 1,
                rev: 1,
                actor: "agent:claude".into(),
                key_prefix: "b1".into(),
                tool: "apply_commands".into(),
                commands: 4,
                written: 4,
                atomic: false,
                first_seq: 1,
                last_seq: 4,
                at_ms: 1_700_000_000_000,
                note: None,
                review: ReviewState::Unreviewed,
                reviewed_by: None,
                reviewed_at_ms: None,
            },
            unreviewed_count: count,
        },
    }
}

fn with_report() -> Vec<meldframe_protocol::Node> {
    vec![
        frame("f1", "Landing", 600.0, 400.0),
        card("r1", "f1"),
        text_node("t1", "f1", "Hero Title"),
    ]
}

fn clean() -> Vec<meldframe_protocol::Node> {
    vec![frame("f1", "Landing", 600.0, 400.0), card("r1", "f1")]
}

fn too_large_for_html() -> Vec<meldframe_protocol::Node> {
    // 15 texts of 20,000 characters, the most a text holds, are past the 256 KiB the export may make.
    let mut nodes = vec![frame("f1", "Huge", 600.0, 400.0)];
    for i in 0..15 {
        let mut t = text_node(&format!("t{i}"), "f1", "Long text");
        t.text = "x".repeat(20_000);
        nodes.push(t);
    }
    nodes
}

/// A dialog open on `f1` of `nodes`, then each of `steps` pressed in order.
fn open(
    theme: Theme,
    nodes: Vec<meldframe_protocol::Node>,
    adapters: Adapters,
    steps: &[&str],
) -> LiveRt {
    let mut rt = live_with(theme, nodes, adapters);
    let id = rt.state.app.nodes()[0].id.clone();
    select(&mut rt, &[&id]);
    press(&mut rt, "export-html");
    for s in steps {
        press(&mut rt, s);
    }
    rt
}

/// The platform of a browser: a copy that the page has not answered, and a download that is only started.
fn later() -> Adapters {
    Adapters::Memory {
        clipboard: MemoryClipboard::replying(Ok(Copied::Pending(1))),
        files: MemorySave::answering(Ok(Saved::Started)),
    }
}

/// The PNG tab of a platform that cannot draw a PNG.
fn no_png(theme: Theme) -> LiveRt {
    let mut rt = open(theme, clean(), later(), &["tab-png"]);
    rt.update(|s, _| s.png_unavailable = Some(export_ui_rune::NO_PNG_IN_BROWSER));
    super::rig::settle(&mut rt);
    rt
}

pub fn states(theme: Theme) -> Vec<(String, LiveRt)> {
    let ok = || memory(Ok(()), Ok(Saved::Done));
    let name = |n: &str| format!("dialog-{n}.{}", theme.name());
    let mut counted = open(theme, with_report(), ok(), &[]);
    tell(&mut counted, unreviewed(3));
    let mut none_waiting = open(theme, clean(), ok(), &[]);
    tell(&mut none_waiting, unreviewed(0));
    vec![
        (name("html-tailwind"), open(theme, with_report(), ok(), &[])),
        (
            name("html-stylesheet"),
            open(theme, with_report(), ok(), &["export-file-css"]),
        ),
        (
            name("html-plain-css"),
            open(theme, with_report(), ok(), &["export-style-css"]),
        ),
        (name("review-count"), counted),
        (name("no-review-no-report"), none_waiting),
        (
            name("html-too-large"),
            open(theme, too_large_for_html(), ok(), &[]),
        ),
        (
            name("said-copied"),
            open(theme, clean(), ok(), &["export-copy"]),
        ),
        (
            name("said-failed"),
            open(theme, clean(), Adapters::Null, &["export-save"]),
        ),
        (name("png-ready"), open(theme, clean(), ok(), &["tab-png"])),
        (name("png-unavailable"), no_png(theme)),
        (
            name("said-copying"),
            open(theme, clean(), later(), &["export-copy"]),
        ),
        (
            name("said-started"),
            open(theme, clean(), later(), &["export-save"]),
        ),
        (
            name("png-scale-2x"),
            open(theme, clean(), ok(), &["tab-png", "export-dialog-scale-2"]),
        ),
        (
            name("png-too-large"),
            open(
                theme,
                vec![frame("big", "Wide", 1440.0, 900.0)],
                ok(),
                &["tab-png", "export-dialog-scale-4"],
            ),
        ),
        (
            name("png-no-scale-fits"),
            open(
                theme,
                vec![frame("huge", "Huge", 9000.0, 9000.0)],
                ok(),
                &["tab-png", "export-dialog-scale-0.5"],
            ),
        ),
    ]
}
