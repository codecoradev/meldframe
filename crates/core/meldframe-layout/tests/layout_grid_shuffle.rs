//! Grid layout core, determinism with hug (E3.6 slice 2b, `docs/grid-layout.md` section 5.3): two files that differ only in
//! the order of the node list, or in the names of the ids when those sort the same, lay out to the same boxes, to the bit.
//! The grids here hug, span hug tracks, wrap texts and nest, so the hug sizing, the span rule and the memo are all in the
//! comparison. A failing seed prints itself, and `MELDFRAME_SEED=<n>` replays one.

// Under WASM the same tests run through wasm-bindgen-test (`just wasm-test`).
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use common::node;
use meldframe_layout::{Rect, StubMeasurer, compute_rects};
use meldframe_protocol::{Node, SizeMode};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// A small deterministic generator (xorshift), so a failing seed replays.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed * 2_654_435_761 + 0x9E37_79B9)
    }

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

    /// A Fisher-Yates shuffle.
    fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i as u64 + 1) as usize;
            v.swap(i, j);
        }
    }
}

fn track(rng: &mut Rng) -> Value {
    match rng.below(3) {
        0 => json!({ "kind": "fixed", "size": 10 + rng.below(60) }),
        1 => json!({ "kind": "fill", "size": 1 + rng.below(3) }),
        _ => json!({ "kind": "hug" }),
    }
}

const WORDS: [&str; 5] = ["a", "bb ccc", "dd ee ff", "gggg", "hh ii jj kk ll"];

/// The fields of the grid frame `id`: random tracks, size modes that hug on either axis, gap, padding and alignment.
fn frame(rng: &mut Rng, hug_ok: bool) -> Value {
    let columns: Vec<Value> = (0..rng.below(5)).map(|_| track(rng)).collect();
    let rows: Vec<Value> = (0..rng.below(3)).map(|_| track(rng)).collect();
    let mode = |rng: &mut Rng| {
        if hug_ok {
            rng.pick(&["fixed", "hug", "hug"])
        } else {
            "fixed"
        }
    };
    json!({
        "layout": "grid", "w": 120 + rng.below(200), "h": 80 + rng.below(200),
        "sw": mode(rng), "sh": mode(rng),
        "padding": rng.below(12), "gap": rng.below(9), "columns": columns, "rows": rows,
        "justify": rng.pick(&["start", "center", "end", "between"]),
        "align": rng.pick(&["start", "center", "end"]),
    })
}

/// One child of a grid: a rect, a text, or (sometimes) a nested grid with a rect in it; fixed, fill or hug, with cells,
/// spans, margins and, now and then, the same position as a sibling (so that the ids break the tie).
fn child(rng: &mut Rng, k: u64, out: &mut Vec<Node>) {
    let id = format!("k{k}");
    let mut f = json!({
        "pos": format!("p{}", rng.below(6)),
        "w": 5 + rng.below(60), "h": 5 + rng.below(40),
        "sw": rng.pick(&["fixed", "fill"]), "sh": rng.pick(&["fixed", "fill"]),
        "marL": rng.below(6), "marT": rng.below(6), "marB": rng.below(3),
        "absolute": rng.below(12) == 0,
    });
    match rng.below(4) {
        0 => {
            f["cell"] = json!({
                "col": 1 + rng.below(5), "row": 1 + rng.below(4),
                "colSpan": 1 + rng.below(3), "rowSpan": 1 + rng.below(2),
            });
        }
        1 => f["cell"] = json!({ "colSpan": 1 + rng.below(3), "rowSpan": 1 + rng.below(2) }),
        _ => {}
    }
    match rng.below(5) {
        0 => {
            f["text"] = json!(rng.pick(&WORDS));
            f["fontSize"] = json!(10);
            f["sw"] = json!(rng.pick(&["hug", "fill"]));
            f["sh"] = json!("hug");
            out.push(node(&id, "text", Some("g"), f));
        }
        1 => {
            let mut inner = frame(rng, true);
            inner.as_object_mut().unwrap().extend(
                f.as_object()
                    .unwrap()
                    .iter()
                    .filter(|(key, _)| {
                        ["pos", "cell", "absolute", "marL", "marT", "marB"].contains(&key.as_str())
                    })
                    .map(|(a, b)| (a.clone(), b.clone())),
            );
            inner["sw"] = json!(rng.pick(&["fixed", "hug", "fill"]));
            out.push(node(&id, "frame", Some("g"), inner));
            let name = format!("{id}-in");
            out.push(node(&name, "text", Some(&id), json!({ "text": rng.pick(&WORDS), "fontSize": 10, "sw": rng.pick(&["hug", "fill"]), "sh": "hug" })));
            out.push(node(
                &format!("{id}-r"),
                "rect",
                Some(&id),
                json!({ "pos": "z", "sw": "fill", "h": 7 }),
            ));
        }
        _ => out.push(node(&id, "rect", Some("g"), f)),
    }
}

/// A random file: one grid frame `g` that may hug, with up to twelve children.
fn random_file(seed: u64) -> Vec<Node> {
    let mut rng = Rng::new(seed);
    let mut nodes = vec![node("g", "frame", None, frame(&mut rng, true))];
    for k in 0..1 + rng.below(12) {
        child(&mut rng, k, &mut nodes);
    }
    nodes
}

fn boxes(nodes: &[Node]) -> BTreeMap<String, Rect> {
    compute_rects(nodes, &StubMeasurer).into_iter().collect()
}

/// The seeds to run: all of 1 to 400, or the one in `MELDFRAME_SEED`. The environment does not reach a WASM test, which
/// runs the 400.
fn seeds() -> Vec<u64> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(s) = std::env::var("MELDFRAME_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
    {
        return vec![s];
    }
    (1..=400).collect()
}

#[test]
fn any_order_of_the_node_list_gives_the_same_boxes() {
    for seed in seeds() {
        let nodes = random_file(seed);
        let want = boxes(&nodes);
        let mut rng = Rng::new(seed ^ 0xABCD);
        for round in 0..4 {
            let mut shuffled = nodes.clone();
            rng.shuffle(&mut shuffled);
            assert_eq!(boxes(&shuffled), want, "seed {seed}, shuffle {round}");
        }
    }
}

#[test]
fn the_drawing_order_is_the_same_for_any_order_of_the_node_list() {
    // Not only the boxes: the list of boxes in drawing order (parents before children, siblings by position then id).
    for seed in seeds().into_iter().take(100) {
        let nodes = random_file(seed);
        let want = compute_rects(&nodes, &StubMeasurer);
        let mut shuffled = nodes.clone();
        Rng::new(seed ^ 0x1234).shuffle(&mut shuffled);
        assert_eq!(compute_rects(&shuffled, &StubMeasurer), want, "seed {seed}");
    }
}

#[test]
fn ids_that_sort_the_same_give_the_same_boxes() {
    // The ids are only names to the layout, apart from breaking a tie of positions: a prefix on every id keeps the order.
    for seed in seeds().into_iter().take(100) {
        let nodes = random_file(seed);
        let renamed: Vec<Node> = nodes
            .iter()
            .map(|n| {
                let mut n = n.clone();
                n.id = format!("zz-{}", n.id);
                n.parent_id = n.parent_id.map(|p| format!("zz-{p}"));
                n
            })
            .collect();
        let want: BTreeMap<String, Rect> = boxes(&nodes)
            .into_iter()
            .map(|(id, r)| (format!("zz-{id}"), r))
            .collect();
        assert_eq!(boxes(&renamed), want, "seed {seed}");
    }
}

#[test]
fn the_same_list_twice_gives_the_same_boxes_to_the_bit() {
    for seed in seeds() {
        let nodes = random_file(seed);
        assert_eq!(
            compute_rects(&nodes, &StubMeasurer),
            compute_rects(&nodes, &StubMeasurer),
            "seed {seed}"
        );
    }
}

#[test]
fn every_box_is_finite_and_no_size_is_negative_with_hug_content() {
    for seed in seeds() {
        for (id, r) in compute_rects(&random_file(seed), &StubMeasurer) {
            let ok = [r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) && r.w >= 0.0 && r.h >= 0.0;
            assert!(ok, "seed {seed}, {id}: {r:?}");
        }
    }
}

#[test]
fn the_generator_reaches_the_cases_it_exists_for() {
    // A guard on the test itself: over the seeds there must be grids that hug an axis, with a hug track under a span, a
    // wrapped text and a nested grid, or the comparisons above would pass on files that never use the new code.
    let (mut hugs, mut spans, mut texts, mut nested) = (0, 0, 0, 0);
    for seed in 1..=400 {
        let nodes = random_file(seed);
        let g = &nodes[0];
        hugs += usize::from(g.sw == SizeMode::Hug || g.sh == SizeMode::Hug);
        spans += nodes
            .iter()
            .filter(|n| n.cell.is_some_and(|c| c.col_span > 1 || c.row_span > 1))
            .count();
        texts += nodes.iter().filter(|n| n.text.contains(' ')).count();
        nested += nodes.iter().filter(|n| n.id.ends_with("-r")).count();
    }
    assert!(
        hugs > 100 && spans > 100 && texts > 50 && nested > 50,
        "{hugs} {spans} {texts} {nested}"
    );
}
