//! E3.6 slice 3: the export of a grid frame, one test per row of `docs/grid-layout.md` section 7 (the declarations
//! of a grid frame and of a child of one, rules G6 a and G6 b), the Tailwind classes of section 7.2, and the guard
//! that slice 3 removes.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod support;
use serde_json::{Value, json};
use support::*;

/// A grid frame `f` of 400 by 200 with the given tracks and children. `cols` is the JSON of `columns`.
fn gridf(cols: Value, rows: Value, kids: Vec<Value>) -> Value {
    let mut f = json!({"layout": "grid"});
    let o = f.as_object_mut().unwrap();
    if !cols.is_null() {
        o.insert("columns".into(), cols);
    }
    if !rows.is_null() {
        o.insert("rows".into(), rows);
    }
    frame(f, kids)
}

#[test]
fn a_grid_frame_writes_display_grid_and_its_tracks() {
    // Columns always (empty list: one fill column), rows only when written, auto rows hug.
    let e = css(gridf(
        json!([{"kind": "fixed", "size": 120}, {"kind": "fill", "size": 1}, {"kind": "hug"}]),
        json!([{"kind": "fixed", "size": 64}]),
        vec![json!({"id": "a", "type": "rect", "w": 100, "h": 30})],
    ));
    let f = rule(&e, "f").expect("a rule for the frame");
    assert!(f.contains("display:grid"), "{f}");
    assert!(
        f.contains("grid-template-columns:120px minmax(0,1fr) max-content"),
        "{f}"
    );
    assert!(f.contains("grid-template-rows:64px"), "{f}");
    assert!(f.contains("grid-auto-rows:max-content"), "{f}");
    assert!(!f.contains("display:flex"), "{f}");
    assert!(!f.contains("flex-direction"), "{f}");
    // No rows written: no grid-template-rows.
    let e = css(gridf(json!([]), json!(null), vec![]));
    let f = rule(&e, "f").unwrap();
    assert!(f.contains("grid-template-columns:minmax(0,1fr)"), "{f}");
    assert!(!f.contains("grid-template-rows"), "{f}");
}

#[test]
fn a_fill_track_of_a_frame_that_hugs_that_axis_is_max_content() {
    // Rule G6 a: the weights mean nothing on a hug axis.
    let mut list = gridf(
        json!([{"kind": "fill", "size": 2}]),
        json!(null),
        vec![json!({"id": "a", "type": "rect", "w": 30, "h": 20})],
    );
    list[0]["sw"] = json!("hug");
    let e = css(list);
    let f = rule(&e, "f").unwrap();
    assert!(f.contains("grid-template-columns:max-content"), "{f}");
    // The frame hugs the axis: fit-content on the width, as a flow hug is written.
    assert!(f.contains("width:fit-content"), "{f}");
}

#[test]
fn justify_and_align_in_a_grid_are_item_rules_with_safe() {
    let e = css(gridf(
        json!([{"kind": "fill"}]),
        json!(null),
        vec![json!({"id": "a", "type": "rect", "w": 30, "h": 20})],
    ));
    let f = rule(&e, "f").unwrap();
    // Defaults are start, and the plan says the two item rules are always written.
    assert!(f.contains("justify-items:start"), "{f}");
    assert!(f.contains("align-items:start"), "{f}");
    let mut list = gridf(
        json!([{"kind": "fill"}]),
        json!(null),
        vec![json!({"id": "a", "type": "rect"})],
    );
    list[0]["justify"] = json!("center");
    list[0]["align"] = json!("end");
    let e = css(list);
    let f = rule(&e, "f").unwrap();
    assert!(f.contains("justify-items:safe center"), "{f}");
    assert!(f.contains("align-items:safe end"), "{f}");
}

#[test]
fn a_fill_child_of_a_grid_stretches_across_fixed_tracks_and_takes_no_flex() {
    // G6 does not turn this fill fixed on the width (the span is the fill column of a frame fixed on the axis);
    // on the height it sits in an auto row, which hugs, so G6 b keeps the stored height (see the test below).
    let kids =
        vec![json!({"id": "a", "type": "rect", "w": 30, "h": 20, "sw": "fill", "sh": "fill"})];
    let e = css(gridf(json!([{"kind": "fill"}]), json!(null), kids.clone()));
    let r = rule(&e, "a").unwrap();
    assert!(r.contains("justify-self:stretch"), "{r}");
    assert!(r.contains("height:20px"), "{r}");
    assert!(!r.contains("align-self"), "{r}");
    assert!(!r.contains("flex"), "{r}");
    assert!(!r.contains("width:"), "{r}");
    // With an explicit fill row the same child stretches on both axes.
    let e = css(gridf(
        json!([{"kind": "fill"}]),
        json!([{"kind": "fill"}]),
        kids,
    ));
    let r = rule(&e, "a").unwrap();
    assert!(r.contains("justify-self:stretch"), "{r}");
    assert!(r.contains("align-self:stretch"), "{r}");
}

#[test]
fn a_fill_child_whose_span_holds_a_hug_track_keeps_its_size() {
    // Rule G6 b: fixed at the stored size, no stretch. The child spans the fill and the hug column.
    let kids = vec![json!({
        "id": "a", "type": "rect", "w": 30, "h": 20, "sw": "fill",
        "cell": {"colSpan": 2}
    })];
    let e = css(gridf(
        json!([{"kind": "fill"}, {"kind": "hug"}]),
        json!(null),
        kids,
    ));
    let r = rule(&e, "a").unwrap();
    assert!(r.contains("width:30px"), "{r}");
    assert!(!r.contains("justify-self"), "{r}");
    // A one-column span in the hug column only is G6 b too.
    let kids = vec![json!({
        "id": "b", "type": "rect", "w": 30, "h": 20, "sw": "fill",
        "cell": {"col": 2, "row": 1}
    })];
    let e = css(gridf(
        json!([{"kind": "fill"}, {"kind": "hug"}]),
        json!(null),
        kids,
    ));
    let r = rule(&e, "b").unwrap();
    assert!(r.contains("width:30px"), "{r}");
    assert!(!r.contains("justify-self"), "{r}");
}

#[test]
fn a_fixed_child_of_a_grid_takes_no_flex_shrink() {
    let kids = vec![json!({"id": "a", "type": "rect", "w": 30, "h": 20})];
    let e = css(gridf(json!([{"kind": "fill"}]), json!(null), kids));
    let r = rule(&e, "a").unwrap();
    assert!(r.contains("width:30px;height:20px"), "{r}");
    assert!(!r.contains("flex-shrink"), "{r}");
}

#[test]
fn an_explicit_cell_is_written_and_span_one_is_bare() {
    let kids = vec![
        json!({"id": "a", "type": "rect", "cell": {"col": 2, "row": 1}}),
        json!({"id": "b", "type": "rect", "cell": {"col": 1, "row": 2, "colSpan": 3}}),
        json!({"id": "c", "type": "rect", "cell": {"colSpan": 2, "rowSpan": 2}}),
    ];
    // Three columns, so `b`'s span of 3 fits its explicit cell.
    let e = css(gridf(
        json!([{"kind": "fixed", "size": 50}, {"kind": "fill"}, {"kind": "fill"}]),
        json!(null),
        kids,
    ));
    let a = rule(&e, "a").unwrap();
    // Span 1 is the bare line number.
    assert!(
        a.contains("grid-column:2;") || a.contains("grid-column:2}"),
        "{a}"
    );
    assert!(!a.contains("span 1"), "{a}");
    assert!(
        a.contains("grid-row:1;") || a.contains("grid-row:1}"),
        "{a}"
    );
    let b = rule(&e, "b").unwrap();
    assert!(b.contains("grid-column:1 / span 3"), "{b}");
    let c = rule(&e, "c").unwrap();
    assert!(c.contains("grid-column:span 2"), "{c}");
    assert!(c.contains("grid-row:span 2"), "{c}");
    assert!(
        !c.contains("/ span"),
        "an auto-placed child writes no line: {c}"
    );
}

#[test]
fn a_cell_past_the_last_column_is_written_as_the_core_placed_it() {
    // Three columns; the cell names column 5: outside, so the core auto-places with the span clamped to the columns.
    let kids = vec![json!({"id": "a", "type": "rect", "cell": {"col": 5, "row": 1, "colSpan": 2}})];
    let e = css(gridf(
        json!([{"kind": "fill"}, {"kind": "fill"}, {"kind": "fill"}]),
        json!(null),
        kids,
    ));
    let a = rule(&e, "a").unwrap();
    assert!(
        a.contains("grid-column:span 2"),
        "the clamped span of an auto-placed child: {a}"
    );
    assert!(!a.contains("/ span 1"), "{a}");
    // A child that is auto-placed anyway keeps its span above one, clamped at the columns.
    let kids = vec![json!({"id": "b", "type": "rect", "cell": {"colSpan": 5}})];
    let e = css(gridf(
        json!([{"kind": "fill"}, {"kind": "fill"}]),
        json!(null),
        kids,
    ));
    let b = rule(&e, "b").unwrap();
    assert!(
        b.contains("grid-column:span 2"),
        "clamped at 2 columns: {b}"
    );
}

#[test]
fn a_hug_text_in_a_grid_is_pinned_as_today() {
    let t = json!({"id": "t", "type": "text", "text": "Hello", "fontSize": 20, "sw": "hug", "sh": "hug"});
    let e = css(gridf(
        json!([{"kind": "fixed", "size": 100}]),
        json!(null),
        vec![t],
    ));
    let r = rule(&e, "t").unwrap();
    assert!(r.contains("width:auto;min-width:50px"), "{r}");
}

#[test]
fn the_tailwind_classes_of_a_grid() {
    let kids = vec![
        json!({"id": "a", "type": "rect", "w": 30, "h": 20, "sw": "fill"}),
        json!({"id": "b", "type": "rect", "cell": {"col": 2, "row": 1, "colSpan": 1}}),
    ];
    let mut list = gridf(
        json!([{"kind": "fixed", "size": 120}, {"kind": "fill", "size": 1}]),
        json!([{"kind": "fixed", "size": 64}]),
        kids,
    );
    list[0]["justify"] = json!("center");
    let e = tailwind(list);
    let f = classes(&e, "f");
    assert!(f.contains(&"grid"), "{f:?}");
    assert!(f.contains(&"grid-cols-[120px_minmax(0,1fr)]"), "{f:?}");
    assert!(f.contains(&"grid-rows-[64px]"), "{f:?}");
    assert!(f.contains(&"auto-rows-max"), "{f:?}");
    assert!(f.contains(&"[justify-items:safe_center]"), "{f:?}");
    let a = classes(&e, "a");
    assert!(a.contains(&"justify-self-stretch"), "{a:?}");
    // The height is fixed in this file, so the cross axis takes no self rule.
    assert!(a.contains(&"h-[20px]"), "{a:?}");
    let b = classes(&e, "b");
    assert!(b.contains(&"col-[2]"), "{b:?}");
    assert!(b.contains(&"row-[1]"), "{b:?}");
}

#[test]
fn the_guard_is_gone_a_grid_file_passes_the_check() {
    // Slice 3 removes the refusal of `layout: grid`: the core lays it out and the export writes it.
    let e = css(gridf(
        json!([{"kind": "fixed", "size": 50}]),
        json!(null),
        vec![json!({"id": "a", "type": "rect", "w": 30, "h": 20})],
    ));
    assert!(rule(&e, "f").unwrap().contains("display:grid"));
}

#[test]
fn a_fill_child_in_an_auto_row_keeps_its_height() {
    // Rows past the explicit list are auto rows and auto rows hug (`grid-auto-rows:max-content`), so a fill child
    // there is G6 b: fixed at its stored height, not stretched. The fuzz caught the missing arm (fg-000).
    let kids = vec![json!({
        "id": "a", "type": "rect", "w": 20, "h": 99, "sw": "fill", "sh": "fill",
        "cell": {"col": 1, "row": 2}
    })];
    let e = css(gridf(
        json!([{"kind": "fill"}]),
        json!([{"kind": "fixed", "size": 30}]),
        kids,
    ));
    let r = rule(&e, "a").unwrap();
    assert!(r.contains("height:99px"), "{r}");
    assert!(!r.contains("align-self"), "{r}");
    // The width stretches in the fill column of a frame fixed on the axis: G6 b is only the height here.
    assert!(r.contains("justify-self:stretch"), "{r}");
}
