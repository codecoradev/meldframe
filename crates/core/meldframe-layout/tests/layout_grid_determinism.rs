//! Grid layout core, determinism (E3.6 slice 2a, `docs/grid-layout.md` section 5.3): the boxes are a function of the node
//! list and the measurer only. The same list twice gives the same boxes to the bit, and a list in another order gives
//! them too, because children are placed in sibling order (position, then id), never in list order.

// Under WASM the same tests run through wasm-bindgen-test (`just wasm-test`).
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::{assert_box, node, rect_of};
use meldframe_layout::{Rect, StubMeasurer, compute_rects};
use meldframe_protocol::Node;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// A small deterministic generator (xorshift), so a failing seed replays.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len() as u64) as usize]
    }
}

fn track(rng: &mut Rng) -> Value {
    match rng.below(3) {
        0 => json!({ "kind": "fixed", "size": 20 + rng.below(80) }),
        1 => json!({ "kind": "fill", "size": 1 + rng.below(3) }),
        _ => json!({ "kind": "hug" }),
    }
}

/// A random grid frame with up to nine children, with explicit cells, spans, margins, alignment and a nested grid.
fn random_grid(seed: u64) -> Vec<Node> {
    let mut rng = Rng(seed * 2_654_435_761 + 1);
    let columns: Vec<Value> = (0..1 + rng.below(4)).map(|_| track(&mut rng)).collect();
    let rows: Vec<Value> = (0..rng.below(3)).map(|_| track(&mut rng)).collect();
    let mut nodes = vec![node(
        "g",
        "frame",
        None,
        json!({
            "layout": "grid", "w": 150 + rng.below(250), "h": 100 + rng.below(200),
            "padding": rng.below(17), "gap": rng.below(11), "columns": columns, "rows": rows,
            "justify": rng.pick(&["start", "center", "end", "between"]),
            "align": rng.pick(&["start", "center", "end"]),
        }),
    )];
    for k in 0..1 + rng.below(9) {
        let mut f = json!({
            "pos": format!("p{k:02}"),
            "w": 5 + rng.below(60), "h": 5 + rng.below(40),
            "sw": rng.pick(&["fixed", "fill"]), "sh": rng.pick(&["fixed", "fill"]),
            "marL": rng.below(6), "marT": rng.below(6),
        });
        if rng.below(3) == 0 {
            f["cell"] = json!({
                "col": 1 + rng.below(5), "row": 1 + rng.below(4),
                "colSpan": 1 + rng.below(3), "rowSpan": 1 + rng.below(2),
            });
        } else if rng.below(3) == 0 {
            f["cell"] = json!({ "colSpan": 1 + rng.below(3) });
        }
        let id = format!("k{k}");
        if k == 0 && rng.below(4) == 0 {
            f["layout"] = json!("grid");
            f["type"] = json!("frame");
            nodes.push(node(&id, "frame", Some("g"), f));
            nodes.push(node(
                "inner",
                "rect",
                Some(&id),
                json!({ "sw": "fill", "h": 7 }),
            ));
        } else {
            nodes.push(node(&id, "rect", Some("g"), f));
        }
    }
    nodes
}

fn boxes(nodes: &[Node]) -> BTreeMap<String, Rect> {
    compute_rects(nodes, &StubMeasurer).into_iter().collect()
}

#[test]
fn the_same_list_twice_gives_the_same_boxes_to_the_bit() {
    for seed in 1..=100 {
        let nodes = random_grid(seed);
        let (a, b) = (
            compute_rects(&nodes, &StubMeasurer),
            compute_rects(&nodes, &StubMeasurer),
        );
        assert_eq!(a, b, "seed {seed}");
    }
}

#[test]
fn a_list_in_another_order_lays_out_the_same() {
    for seed in 1..=100 {
        let nodes = random_grid(seed);
        let want = boxes(&nodes);
        let mut reversed = nodes.clone();
        reversed.reverse();
        assert_eq!(boxes(&reversed), want, "seed {seed}, reversed");
        let mut rotated = nodes.clone();
        rotated.rotate_left(nodes.len() / 2);
        assert_eq!(boxes(&rotated), want, "seed {seed}, rotated");
    }
}

#[test]
fn every_box_is_finite_and_no_size_is_negative() {
    for seed in 1..=100 {
        for (id, r) in compute_rects(&random_grid(seed), &StubMeasurer) {
            let ok = [r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) && r.w >= 0.0 && r.h >= 0.0;
            assert!(ok, "seed {seed}, {id}: {r:?}");
        }
    }
}

#[test]
fn children_are_placed_in_sibling_order_not_list_order() {
    // `pos` says b comes before a, though the list has a first: b takes the first cell.
    let nodes = [
        node(
            "g",
            "frame",
            None,
            json!({
                "layout": "grid", "padding": 0, "gap": 0, "w": 100, "h": 100,
                "columns": [{ "kind": "fixed", "size": 50 }, { "kind": "fixed", "size": 50 }]
            }),
        ),
        node(
            "a",
            "rect",
            Some("g"),
            json!({ "pos": "b", "w": 10, "h": 10 }),
        ),
        node(
            "b",
            "rect",
            Some("g"),
            json!({ "pos": "a", "w": 10, "h": 10 }),
        ),
    ];
    assert_box("b", rect_of(&nodes, "b"), 0.0, 0.0, 10.0, 10.0);
    assert_box("a", rect_of(&nodes, "a"), 50.0, 0.0, 10.0, 10.0);
}

#[test]
fn a_grid_frame_is_never_laid_out_as_a_column() {
    // The same children in a column stack; in a grid with two columns they sit side by side.
    let kids = |layout: &str| {
        vec![
            node(
                "g",
                "frame",
                None,
                json!({
                    "layout": layout, "padding": 0, "gap": 0, "w": 100, "h": 100,
                    "columns": [{ "kind": "fixed", "size": 50 }, { "kind": "fixed", "size": 50 }]
                }),
            ),
            node(
                "a",
                "rect",
                Some("g"),
                json!({ "pos": "a", "w": 10, "h": 10 }),
            ),
            node(
                "b",
                "rect",
                Some("g"),
                json!({ "pos": "b", "w": 10, "h": 10 }),
            ),
        ]
    };
    assert_box(
        "column b",
        rect_of(&kids("column"), "b"),
        0.0,
        10.0,
        10.0,
        10.0,
    );
    assert_box("grid b", rect_of(&kids("grid"), "b"), 50.0, 0.0, 10.0, 10.0);
}

#[test]
fn a_grid_frame_that_hugs_is_sized_from_its_tracks_not_read_as_a_column() {
    // Two hug columns: 10 + 30 = 40 wide and 10 high. Not the stored 200 by 100, and not what a column would give (30 wide,
    // 20 high).
    let nodes = [
        node(
            "g",
            "frame",
            None,
            json!({
                "layout": "grid", "padding": 0, "gap": 0, "sw": "hug", "sh": "hug", "w": 200, "h": 100,
                "columns": [{ "kind": "hug" }, { "kind": "hug" }]
            }),
        ),
        node(
            "a",
            "rect",
            Some("g"),
            json!({ "pos": "a", "w": 10, "h": 10 }),
        ),
        node(
            "b",
            "rect",
            Some("g"),
            json!({ "pos": "b", "w": 30, "h": 10 }),
        ),
    ];
    assert_box("g", rect_of(&nodes, "g"), 0.0, 0.0, 40.0, 10.0);
}

#[test]
fn a_grid_as_a_child_of_a_row_hugs_nothing_new_and_is_sized_as_asked() {
    // A fixed grid inside a hug row: the row hugs the grid's stored width plus its padding.
    let nodes = [
        node(
            "r",
            "frame",
            None,
            json!({ "layout": "row", "padding": 4, "gap": 0, "sw": "hug", "sh": "hug" }),
        ),
        node(
            "g",
            "frame",
            Some("r"),
            json!({ "layout": "grid", "padding": 0, "w": 60, "h": 30 }),
        ),
    ];
    assert_box("r", rect_of(&nodes, "r"), 0.0, 0.0, 68.0, 38.0);
    assert_box("g", rect_of(&nodes, "g"), 4.0, 4.0, 60.0, 30.0);
}
