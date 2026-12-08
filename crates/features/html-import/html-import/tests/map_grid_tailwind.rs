//! A page of Tailwind classes that holds a grid (`docs/import-html.md` section 13): the utilities the export writes for
//! a grid (`grid`, `grid-cols-[..]`, `grid-rows-[..]`, `col-[..]`, `row-[..]`, `auto-rows-max`, `justify-items-start`,
//! `justify-self-stretch`, `self-stretch` and the arbitrary properties for the alignment) are read as the declarations
//! they stand for, so a page and its classes make the same grid.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod map_common;
use html_import::map::Imported;
use map_common::*;
use meldframe_protocol::{Align, Justify, LayoutMode, SizeMode};

const FRAME: &str = "grid grid-cols-[120px_minmax(0,1fr)_minmax(0,2fr)_max-content] grid-rows-[64px_minmax(0,2fr)] auto-rows-max gap-[12px] justify-items-start [align-items:safe_center] w-[500px] h-[300px]";

#[test]
fn the_classes_of_an_exported_grid_make_the_grid() {
    let i = run(&format!(
        "<div id=g class=\"{FRAME}\">\
         <div id=a class=\"w-[10px] h-[10px]\"></div>\
         <div id=b class=\"col-[2] row-[2] justify-self-stretch self-stretch\"></div>\
         <div id=c class=\"col-[span_2] row-[span_2]\"></div>\
         <div id=d class=\"col-[1_/_span_2] row-[1_/_span_2] w-[4px] h-[4px]\"></div></div>"
    ));
    let ns = nodes(&i);
    let g = named(&ns, "g");
    assert_eq!(g.layout, LayoutMode::Grid);
    assert_eq!(
        g.columns,
        [fixed(120.0), share(None), share(Some(2.0)), hug()]
    );
    assert_eq!(g.rows, [fixed(64.0), share(Some(2.0))]);
    assert_eq!(g.gap, 12.0);
    assert_eq!((g.justify, g.align), (Justify::Start, Align::Center));
    assert_eq!(named(&ns, "a").cell, None);
    assert_eq!(named(&ns, "b").cell, Some(cell(Some(2), Some(2), 1, 1)));
    assert_eq!(named(&ns, "c").cell, Some(cell(None, None, 2, 2)));
    assert_eq!(named(&ns, "d").cell, Some(cell(Some(1), Some(1), 2, 2)));
    // `justify-items-start` makes the items hug; the stretch utilities of one item make it fill.
    assert_eq!(modes(named(&ns, "a")), (SizeMode::Fixed, SizeMode::Fixed));
    assert_eq!(modes(named(&ns, "b")), (SizeMode::Fill, SizeMode::Fill));
    for name in ["g", "a", "b", "c", "d"] {
        assert!(lost(&i, name).is_empty(), "{name}: {:?}", info(&i, name));
        assert!(approx(&i, name).is_empty(), "{name}: {:?}", info(&i, name));
    }
}

#[test]
fn a_class_and_the_same_declaration_in_a_style_attribute_make_the_same_nodes() {
    let by_class = run(
        "<div id=g class=\"grid grid-cols-[50px_minmax(0,1fr)] gap-[4px] justify-items-start auto-rows-max w-[200px]\"><div id=a class=\"col-[2] row-[1] justify-self-stretch w-[1px] h-[1px]\"></div></div>",
    );
    let by_style = run(
        "<div id=g style=\"display:grid;grid-template-columns:50px minmax(0,1fr);gap:4px;justify-items:start;grid-auto-rows:max-content;width:200px\"><div id=a style=\"grid-column:2;grid-row:1;justify-self:stretch;width:1px;height:1px\"></div></div>",
    );
    let json = |i: &Imported| serde_json::to_string(&nodes(i)).unwrap();
    assert_eq!(json(&by_class), json(&by_style));
    assert_eq!(by_class.nodes.len(), by_style.nodes.len());
}

#[test]
fn a_utility_the_export_does_not_write_is_not_read_as_a_grid_one() {
    // The scale is never guessed: `grid-cols-3` is a class of the project's own Tailwind, which the agent sends compiled.
    let i = run(
        "<div id=g class=\"grid grid-cols-3 col-span-2 w-[100px]\"><div style=\"width:5px;height:5px\"></div></div>",
    );
    let g = &nodes(&i)[0];
    assert_eq!(g.layout, LayoutMode::Grid);
    assert!(g.columns.is_empty());
}

#[test]
fn the_compiled_css_of_a_project_is_read_like_the_utilities() {
    // What the agent sends as `css` when its classes are the project's: ordinary rules that the same cascade reads.
    let i = run_css(
        "<div id=g class=\"cols\"><div id=a class=\"wide\" style=\"height:5px\"></div></div>",
        ".cols{display:grid;width:300px;grid-template-columns:repeat(3,minmax(0,1fr));gap:8px}.wide{grid-column:span 2}",
    );
    let ns = nodes(&i);
    assert_eq!(named(&ns, "g").columns.len(), 3);
    assert_eq!(named(&ns, "a").cell, Some(cell(None, None, 2, 1)));
}
