//! The size of a child of a grid (`docs/import-html.md` section 3.4, `docs/grid-layout.md` section 5.1 rules G6 a and
//! G6 b): an item with an auto size stretches into its cell (fill) unless the frame aligns its items or the item says
//! otherwise; a fill never reaches a track that hugs (the core would keep the stored size there), so it hugs. Which
//! track a child lands in is the layout core's own placement, not a second copy of it.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod map_common;
use html_import::map::Imported;
use map_common::*;
use meldframe_protocol::SizeMode::{Fill, Fixed, Hug};

/// A frame of `style` with the children `kids` (each `id=<name>` and a background so that it is a box).
fn grid(style: &str, kids: &str) -> Imported {
    run(&format!(
        "<div id=g style=\"display:grid;width:400px;{style}\">{kids}</div>"
    ))
}

fn k(id: &str, style: &str) -> String {
    format!("<div id={id} style=\"background:#f00;{style}\"></div>")
}

fn m(i: &Imported, id: &str) -> (meldframe_protocol::SizeMode, meldframe_protocol::SizeMode) {
    modes(named(&nodes(i), id))
}

#[test]
fn an_auto_sized_item_fills_a_fixed_or_fill_track_and_hugs_a_row_past_the_template() {
    let i = grid(
        "grid-template-columns:100px 1fr;grid-template-rows:40px",
        &(k("a", "") + &k("b", "") + &k("c", "")),
    );
    assert_eq!(m(&i, "a"), (Fill, Fill));
    assert_eq!(m(&i, "b"), (Fill, Fill));
    // The third item is in the second row, which the template does not name: it hugs (rows past it are hug).
    assert_eq!(m(&i, "c"), (Fill, Hug));
}

#[test]
fn an_item_in_a_hug_column_or_a_hug_row_hugs_on_that_axis() {
    let i = grid(
        "grid-template-columns:max-content 1fr;grid-template-rows:max-content 30px",
        &(k("a", "") + &k("b", "") + &k("c", "") + &k("d", "")),
    );
    assert_eq!(m(&i, "a"), (Hug, Hug));
    assert_eq!(m(&i, "b"), (Fill, Hug));
    assert_eq!(m(&i, "c"), (Hug, Fill));
    assert_eq!(m(&i, "d"), (Fill, Fill));
}

#[test]
fn the_placement_is_the_cores_so_an_explicit_cell_and_the_cursor_agree_with_the_browser() {
    // Row 1 is 20 px and row 2 is 40 px, the first item is put at column 2, row 2; the others fill the free cells in
    // order: (1,1), (2,1), (1,2) and then (1,3), a row the template does not name.
    let i = grid(
        "grid-template-columns:100px 100px;grid-template-rows:20px 40px",
        &(k("a", "grid-column:2;grid-row:2")
            + &k("b", "")
            + &k("c", "")
            + &k("d", "")
            + &k("e", "")),
    );
    for (id, sh) in [
        ("a", Fill),
        ("b", Fill),
        ("c", Fill),
        ("d", Fill),
        ("e", Hug),
    ] {
        assert_eq!(m(&i, id).1, sh, "{id}");
    }
}

#[test]
fn an_absolute_item_takes_no_cell_and_a_hidden_one_neither() {
    let i = grid(
        "position:relative;grid-template-columns:100px;grid-template-rows:20px",
        &("<div id=abs style=\"position:absolute;left:5px;top:5px;width:9px;height:9px\"></div><div style=\"display:none\"></div>"
            .to_string()
            + &k("a", "")),
    );
    // If the absolute box had a cell, `a` would be in the second row and hug there.
    assert_eq!(m(&i, "a"), (Fill, Fill));
}

#[test]
fn an_item_that_spans_a_hug_track_hugs_on_that_axis() {
    let i = grid(
        "grid-template-columns:100px 100px;grid-template-rows:20px max-content",
        &(k("a", "grid-row:1 / span 2") + &k("b", "grid-column:1 / span 2;grid-row:1")),
    );
    assert_eq!(m(&i, "a").1, Hug);
    assert_eq!(m(&i, "b"), (Fill, Fill));
}

#[test]
fn a_fixed_size_is_kept_in_any_track() {
    let i = grid(
        "grid-template-columns:max-content 1fr;grid-template-rows:max-content",
        &k("a", "width:30px;height:20px"),
    );
    assert_eq!(m(&i, "a"), (Fixed, Fixed));
    let a = named(&nodes(&i), "a").clone();
    assert_eq!((a.w, a.h), (30.0, 20.0));
}

#[test]
fn a_frame_that_aligns_its_items_makes_them_hug() {
    let i = grid(
        "grid-template-columns:100px 100px;grid-template-rows:40px;justify-items:start;align-items:center",
        &(k("a", "") + &k("b", "justify-self:stretch") + &k("c", "align-self:stretch")),
    );
    assert_eq!(m(&i, "a"), (Hug, Hug));
    assert_eq!(m(&i, "b"), (Fill, Hug));
    // The third item is in the second row, which is hug whatever it says.
    assert_eq!(m(&i, "c"), (Hug, Hug));
    let i = grid(
        "grid-template-columns:100px 100px;grid-template-rows:40px;justify-items:end;align-items:end",
        &(k("a", "justify-self:stretch;align-self:stretch") + &k("b", "")),
    );
    assert_eq!(m(&i, "a"), (Fill, Fill));
    assert_eq!(m(&i, "b"), (Hug, Hug));
}

#[test]
fn an_item_that_places_itself_differently_from_its_frame_is_listed() {
    let same = grid(
        "justify-items:center;align-items:end;grid-template-columns:100px",
        &k("a", "justify-self:center;align-self:safe end"),
    );
    assert!(lost(&same, "a").is_empty(), "{:?}", lost(&same, "a"));
    // The frame stretches its items, so an own `start` is the frame's `start`; `center` has no place in the model.
    let i = grid(
        "grid-template-columns:100px",
        &(k("a", "justify-self:start;align-self:start")
            + &k("b", "justify-self:center;align-self:end")),
    );
    assert!(lost(&i, "a").is_empty(), "{:?}", lost(&i, "a"));
    let c = codes(&i, "b");
    assert!(
        c.contains(&"refused_not_modelled:justify-self".to_string())
            && c.contains(&"refused_not_modelled:align-self".to_string()),
        "{c:?}"
    );
    // Not a grid item: a `justify-self` means nothing to the model and is still listed.
    let i = run(
        "<div style=\"display:flex;width:100px\"><div id=a style=\"width:5px;height:5px;justify-self:center\"></div></div>",
    );
    assert!(lost(&i, "a").contains(&"justify-self".to_string()));
}

#[test]
fn a_grid_that_hugs_its_width_turns_the_fill_columns_into_hug_for_the_items() {
    // G6 a: a fill track of a frame that hugs on that axis is as large as its content.
    let i = run(
        "<div style=\"width:500px\"><div id=g style=\"display:inline-grid;grid-template-columns:minmax(0,1fr) 50px\"><div id=a style=\"background:#f00\"></div><div id=b style=\"background:#f00\"></div></div></div>",
    );
    assert_eq!(m(&i, "a").0, Hug);
    assert_eq!(m(&i, "b").0, Fill);
    let i = grid(
        "grid-template-columns:minmax(0,1fr) 50px",
        &(k("a", "") + &k("b", "")),
    );
    assert_eq!(m(&i, "a").0, Fill);
}

#[test]
fn a_percentage_is_the_cell_and_hugs_where_the_track_hugs() {
    let i = grid(
        "grid-template-columns:100px max-content;grid-template-rows:20px",
        &(k("a", "width:100%;height:100%") + &k("b", "width:100%;height:100%")),
    );
    assert_eq!(m(&i, "a"), (Fill, Fill));
    assert_eq!(m(&i, "b"), (Hug, Fill));
    assert!(approx(&i, "b").contains(&"width".to_string()));
    // Another percentage is not a cell fraction the model has, and the frame's own size is not what it is a part of.
    let i = grid("grid-template-columns:100px", &k("a", "width:50%"));
    assert!(lost(&i, "a").contains(&"width".to_string()));
}

#[test]
fn a_text_in_a_grid_stretches_or_hugs_like_any_other_item() {
    let i = run(
        "<div style=\"display:grid;width:300px;grid-template-columns:100px max-content\"><p id=a style=\"margin:0\">one</p><p id=b style=\"margin:0\">two</p><span id=c>run</span></div>",
    );
    let ns = nodes(&i);
    assert_eq!(modes(named(&ns, "a")).0, Fill);
    assert_eq!(modes(named(&ns, "b")).0, Hug);
    // The third item is a text in the second row: the row hugs.
    assert_eq!(modes(named(&ns, "c")).1, Hug);
}

#[test]
fn text_that_does_not_wrap_hugs_its_width() {
    let i = run(
        "<div style=\"display:grid;width:300px;grid-template-columns:100px\"><p id=a style=\"margin:0;white-space:nowrap\">one</p></div>",
    );
    assert_eq!(modes(named(&nodes(&i), "a")).0, Hug);
}

#[test]
fn the_margins_of_an_item_are_the_models_margins() {
    let i = grid(
        "grid-template-columns:100px",
        &k("a", "margin:4px 6px;width:20px;height:20px"),
    );
    let a = named(&nodes(&i), "a").clone();
    assert_eq!((a.mar_t, a.mar_r, a.mar_b, a.mar_l), (4.0, 6.0, 4.0, 6.0));
}
