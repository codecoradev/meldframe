//! The round trip of a grid (`docs/import-html.md` sections 3.7 and 13, `docs/grid-layout.md` section 7): a file with a
//! grid frame is exported (`export_frame`, in the css form and in the Tailwind form with the stylesheet it returns) and
//! imported again, and the tracks, the gap, the alignment, the cell of every child and its size come back, with
//! nothing listed as unsupported or converted. Seeded random grids: 300 natively, 20 under WASM; `MELDFRAME_SEEDS` sets
//! the count and `MELDFRAME_SEED=n` replays one. A fill child whose span holds a hug track is not generated: the export
//! writes it as a fixed size (rule G6 b), which is the loss the contract names and `import.rs` already checks.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use export::{ExportOptions, Format, export_frame};
use html_import::map::{Imported, Options, import};
use meldframe_layout::{StubMeasurer, grid_spots};
use meldframe_protocol::{Command, LayoutMode, Node, SizeMode, Track, TrackKind, Variables};
#[path = "roundtrip_common/mod.rs"]
#[allow(dead_code)]
mod common;
use common::Rng;

use serde_json::{Value, json};

fn tracks(r: &mut Rng, most: u64) -> Vec<Value> {
    (0..r.below(most + 1))
        .map(|_| match r.below(3) {
            0 => json!({"kind": "fixed", "size": 20 + r.below(80)}),
            1 => match *r.pick(&[1, 1, 2, 3, 50, 100]) {
                1 => json!({"kind": "fill"}),
                w => json!({"kind": "fill", "size": w}),
            },
            _ => json!({"kind": "hug"}),
        })
        .collect()
}

/// The grid frame `f` and its children, with the spots the layout core gives them.
fn file(seed: u64) -> Vec<Value> {
    let mut r = Rng(seed.wrapping_mul(0x2545_F491_4F6C_DD1D) | 1);
    let columns = tracks(&mut r, 4);
    let rows = tracks(&mut r, 3);
    let ncols = columns.len().max(1) as u64;
    let mut root = json!({"id": "f", "name": "Grid", "type": "frame", "x": 10, "y": 20,
        "w": 300 + r.below(200), "h": 200 + r.below(200), "layout": "grid", "gap": r.below(13),
        "padding": r.below(10), "clip": r.chance(2),
        "align": *r.pick(&["start", "center", "end"]), "justify": *r.pick(&["start", "center", "end"])});
    root["columns"] = Value::Array(columns);
    root["rows"] = Value::Array(rows);
    let mut out = vec![root];
    for i in 0..1 + r.below(6) as usize {
        let mut n = json!({"id": format!("f-{i}"), "name": format!("Item {i}"), "type": "rect", "parentId": "f",
            "pos": format!("a{i}"), "x": 0, "y": 0, "w": 10 + r.below(30), "h": 10 + r.below(30),
            "fill": "#3366ff", "sw": *r.pick(&["fixed", "fill"]), "sh": *r.pick(&["fixed", "fill"])});
        match r.below(4) {
            0 => {
                let span = 1 + r.below(ncols);
                let col = 1 + r.below(ncols - span + 1);
                n["cell"] = json!({"col": col, "row": 1 + r.below(4), "colSpan": span, "rowSpan": 1 + r.below(3)});
            }
            1 => {
                n["cell"] = json!({"colSpan": 1 + r.below(ncols), "rowSpan": 1 + r.below(3)});
            }
            _ => {}
        }
        // A cell that spans nothing and names nothing is no cell.
        if n["cell"]["colSpan"] == json!(1)
            && n["cell"].get("col").is_none()
            && n["cell"]["rowSpan"] == json!(1)
        {
            n.as_object_mut().unwrap().remove("cell");
        }
        out.push(n);
    }
    out
}

/// Does the span of the child at `spot` hold a track that hugs on that axis (rule G6 b)?
fn holds_hug(frame: &Node, spot: (usize, usize, usize, usize)) -> (bool, bool) {
    let hugs = |list: &[Track], from: usize, count: usize, implicit: bool| {
        (from - 1..from - 1 + count).any(|i| match list.get(i) {
            Some(t) => t.kind == TrackKind::Hug,
            None => implicit,
        })
    };
    (
        hugs(&frame.columns, spot.0, spot.2, false),
        hugs(&frame.rows, spot.1, spot.3, true),
    )
}

/// The generator's own rule: a fill on an axis whose track hugs is a fixed size, so the file never says it.
fn settled(mut nodes: Vec<Node>) -> Vec<Node> {
    let spots = grid_spots(&nodes, "f");
    for (id, col, row, cols, rows) in spots {
        let (hw, hh) = holds_hug(&nodes[0], (col, row, cols, rows));
        let n = nodes.iter_mut().find(|n| n.id == id).unwrap();
        if hw {
            n.sw = SizeMode::Fixed;
        }
        if hh {
            n.sh = SizeMode::Fixed;
        }
    }
    nodes
}

fn back(i: &Imported) -> Vec<Node> {
    i.commands
        .iter()
        .map(|c| match c {
            Command::AddNode { node, .. } => node.clone(),
            other => panic!("not an addNode: {other:?}"),
        })
        .collect()
}

fn check(seed: u64, format: Format, nodes: &[Node], vars: &Variables) {
    let ctx =
        |what: &str| format!("seed {seed} {format:?}: {what}; replay with MELDFRAME_SEED={seed}");
    let exp = export_frame(nodes, vars, "f", &ExportOptions::new(format, &StubMeasurer))
        .unwrap_or_else(|e| panic!("{}", ctx(&e.to_string())));
    let css = if format == Format::Tailwind {
        exp.css.as_str()
    } else {
        ""
    };
    let got = import(&exp.html, css, &Options::default())
        .unwrap_or_else(|e| panic!("{}", ctx(&e.to_string())));
    for n in &got.nodes {
        assert!(
            n.unsupported.is_empty() && n.approximated.is_empty(),
            "{}: {} {:?} {:?}\n{}",
            ctx("an export of a grid has nothing unsupported or converted"),
            n.name,
            n.unsupported,
            n.approximated,
            exp.html
        );
    }
    let got = back(&got);
    assert_eq!(got.len(), nodes.len(), "{}", ctx("the number of nodes"));
    let (o, i) = (&nodes[0], &got[0]);
    assert_eq!(i.layout, LayoutMode::Grid, "{}", ctx("layout"));
    // No columns is one fill column, which the export writes out and the import reads as written.
    let one = vec![Track {
        kind: TrackKind::Fill,
        size: None,
    }];
    let cols = |n: &Node| {
        if n.columns.is_empty() {
            one.clone()
        } else {
            n.columns.clone()
        }
    };
    assert_eq!(cols(o), cols(i), "{}\n{}", ctx("columns"), exp.html);
    assert_eq!(o.rows, i.rows, "{}\n{}", ctx("rows"), exp.html);
    assert_eq!(
        (o.gap, o.pad(), o.align, o.justify, o.clip),
        (i.gap, i.pad(), i.align, i.justify, i.clip),
        "{}",
        ctx("gap, padding, alignment and clip")
    );
    for (o, i) in nodes[1..].iter().zip(&got[1..]) {
        let at = |f: &str| ctx(&format!("{} {f}\n{}", o.name, exp.html));
        assert_eq!(o.name, i.name, "{}", at("name"));
        assert_eq!(o.cell, i.cell, "{}", at("cell"));
        assert_eq!((o.sw, o.sh), (i.sw, i.sh), "{}", at("size modes"));
        if o.sw == SizeMode::Fixed {
            assert_eq!(o.w, i.w, "{}", at("w"));
        }
        if o.sh == SizeMode::Fixed {
            assert_eq!(o.h, i.h, "{}", at("h"));
        }
    }
}

fn seeds() -> std::ops::Range<u64> {
    if let Ok(s) = std::env::var("MELDFRAME_SEED") {
        let n: u64 = s.parse().unwrap();
        return n..n + 1;
    }
    let default = if cfg!(target_arch = "wasm32") {
        20
    } else {
        300
    };
    let n = std::env::var("MELDFRAME_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(default);
    0..n
}

fn empty_variables() -> Variables {
    serde_json::from_value(json!({"collections": [], "variables": []})).unwrap()
}

#[test]
fn a_random_grid_exported_and_imported_comes_back_in_both_forms() {
    let vars = empty_variables();
    let (mut spans, mut explicit, mut hugs, mut fills) = (0, 0, 0, 0);
    for seed in seeds() {
        let nodes: Vec<Node> = serde_json::from_value(Value::Array(file(seed))).expect("nodes");
        let nodes = settled(nodes);
        for n in &nodes[1..] {
            spans += usize::from(n.cell.is_some_and(|c| c.col.is_none()));
            explicit += usize::from(n.cell.is_some_and(|c| c.col.is_some()));
            fills += usize::from(n.sw == SizeMode::Fill || n.sh == SizeMode::Fill);
        }
        hugs += usize::from(
            nodes[0]
                .columns
                .iter()
                .chain(&nodes[0].rows)
                .any(|t| t.kind == TrackKind::Hug),
        );
        for format in [Format::Css, Format::Tailwind] {
            check(seed, format, &nodes, &vars);
        }
    }
    // The run has to have reached what it is for.
    if seeds().count() >= 20 {
        assert!(
            spans > 0 && explicit > 0 && hugs > 0 && fills > 0,
            "{spans} {explicit} {hugs} {fills}"
        );
    }
}

#[test]
fn the_grid_of_the_contract_example_comes_back() {
    // Two fixed columns and a fill one, a fill row after a fixed one, a spanning child, an explicit one, a hug column
    // that its text sets, and the two item rules of the contract.
    let nodes: Vec<Node> = serde_json::from_value(json!([
        {"id": "f", "name": "Grid", "type": "frame", "w": 400, "h": 300, "layout": "grid", "gap": 8,
         "columns": [{"kind": "fixed", "size": 120}, {"kind": "fill"}, {"kind": "fill", "size": 2}, {"kind": "hug"}],
         "rows": [{"kind": "fixed", "size": 64}, {"kind": "fill", "size": 2}],
         "align": "center", "justify": "end"},
        {"id": "a", "name": "Wide", "type": "rect", "parentId": "f", "pos": "a0", "w": 10, "h": 10, "fill": "#ff0000",
         "sw": "fill", "sh": "fill", "cell": {"colSpan": 2}},
        {"id": "b", "name": "Placed", "type": "rect", "parentId": "f", "pos": "a1", "w": 30, "h": 20, "fill": "#00ff00",
         "cell": {"col": 2, "row": 2, "colSpan": 2, "rowSpan": 1}},
        {"id": "c", "name": "Free", "type": "rect", "parentId": "f", "pos": "a2", "w": 12, "h": 12, "fill": "#0000ff"}
    ]))
    .unwrap();
    for format in [Format::Css, Format::Tailwind] {
        check(0, format, &nodes, &empty_variables());
    }
}
