//! Grid layout core, cost (E3.6 slice 2b, `docs/grid-layout.md` section 5.4): a grid frame of 5,000 children, with hug
//! tracks, spans, wrapped texts and a frame that hugs, is laid out in a time that grows with the children. The bound is
//! generous on purpose: this is a test that runs in a debug build on a shared machine, so it catches a rule that went
//! quadratic (a cell scan from the start for every child, a size asked again for every track) and not a slow afternoon.
//! The figure NFR-1 cares about (5,000 nodes in single-digit milliseconds) is a release build's, which `just` and CI do
//! not run here; the measured numbers are in the notes of the slice, not asserted. `std::time::Instant` does not exist
//! under WASM, so this file is native only.

#![cfg(not(target_arch = "wasm32"))]

use meldframe_layout::{StubMeasurer, compute_rects, layout_findings};
use meldframe_protocol::Node;
use serde_json::json;
use std::time::{Duration, Instant};

mod common;

use common::node;

/// A grid frame that hugs its height, five columns (fixed, hug, fill, hug, fill), and `n` children in sibling order:
/// mostly rects of different sizes, a text that wraps in every seventh place, and a child that spans two columns in every
/// eleventh.
fn big_grid(n: usize) -> Vec<Node> {
    let mut nodes = vec![node(
        "g",
        "frame",
        None,
        json!({
            "layout": "grid", "w": 2000, "sh": "hug", "padding": 8, "gap": 4,
            "columns": [
                { "kind": "fixed", "size": 120 }, { "kind": "hug" }, { "kind": "fill" },
                { "kind": "hug" }, { "kind": "fill", "size": 2 },
            ],
        }),
    )];
    for k in 0..n {
        let pos = format!("{k:06}");
        let f = if k % 7 == 3 {
            json!({ "pos": pos, "text": "one two three four five six", "fontSize": 12, "sw": "fill", "sh": "hug" })
        } else if k % 11 == 5 {
            json!({ "pos": pos, "w": 40 + (k % 9) * 10, "h": 20, "cell": { "colSpan": 2 } })
        } else {
            json!({ "pos": pos, "w": 20 + (k % 13) * 5, "h": 10 + (k % 5) * 4, "sw": if k % 3 == 0 { "fill" } else { "fixed" } })
        };
        let kind = if k % 7 == 3 { "text" } else { "rect" };
        nodes.push(node(&format!("c{k}"), kind, Some("g"), f));
    }
    nodes
}

/// The most a run of the layout may take, in a debug build on a busy machine. About 65 times what a debug build took on the
/// machine of the slice (15 ms) and about 300 times a release build (3 ms), so that only an algorithm that is not linear
/// can reach it.
const BOUND: Duration = Duration::from_secs(1);

#[test]
fn five_thousand_children_are_laid_out_inside_a_generous_bound() {
    let nodes = big_grid(5_000);
    let start = Instant::now();
    let rects = compute_rects(&nodes, &StubMeasurer);
    let took = start.elapsed();
    assert_eq!(rects.len(), 5_001);
    assert!(took < BOUND, "5,000 children took {took:?}");
    println!("5,000 grid children laid out in {took:?}");
}

#[test]
fn the_findings_of_five_thousand_children_come_inside_the_same_bound() {
    let nodes = big_grid(5_000);
    let start = Instant::now();
    let found = layout_findings(&nodes, &StubMeasurer);
    let took = start.elapsed();
    assert!(took < BOUND, "the findings of 5,000 children took {took:?}");
    // The fill children of the hug and fill tracks are reported, so the pass really read the tracks.
    assert!(found.iter().any(|f| f.code == "fill_under_hug"));
    println!(
        "{} findings for 5,000 grid children in {took:?}",
        found.len()
    );
}

#[test]
fn the_cost_grows_with_the_children_and_not_with_their_square() {
    // Four times the children must not take sixteen times as long; the bound of 12 leaves room for a noisy machine (the
    // best of three runs of each is compared), and a quadratic rule would be at 16 and above.
    let best = |n: usize| {
        let nodes = big_grid(n);
        (0..3)
            .map(|_| {
                let start = Instant::now();
                let _ = compute_rects(&nodes, &StubMeasurer);
                start.elapsed()
            })
            .min()
            .unwrap()
    };
    let (small, large) = (best(1_250), best(5_000));
    let ratio = large.as_secs_f64() / small.as_secs_f64().max(1e-9);
    println!("1,250 children {small:?}, 5,000 children {large:?}, ratio {ratio:.1}");
    assert!(ratio < 12.0, "ratio {ratio:.1}: {small:?} then {large:?}");
}
