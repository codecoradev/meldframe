//! A grid container (`docs/import-html.md` sections 3.4 and 13, `docs/grid-layout.md` section 13): `display: grid` is
//! `layout: grid` with its tracks, one gap and the alignment of the items; what the model does not hold is listed.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod map_common;
use map_common::*;
use meldframe_protocol::{Align, Justify, LayoutMode};

const KID: &str = "<div style=\"width:10px;height:10px\"></div>";

/// The root frame of a grid with `style`, holding one fixed child.
fn grid(style: &str) -> Imported {
    run(&format!(
        "<div id=g style=\"display:grid;width:400px;{style}\">{KID}</div>"
    ))
}

use html_import::map::Imported;

#[test]
fn a_grid_is_a_grid_frame_with_its_tracks_and_its_gap() {
    let i = grid(
        "grid-template-columns:120px minmax(0,1fr) minmax(0, 2fr) max-content;grid-template-rows:64px minmax(0,2fr);gap:12px",
    );
    let g = &nodes(&i)[0];
    assert_eq!(g.layout, LayoutMode::Grid);
    assert_eq!(
        g.columns,
        [fixed(120.0), share(None), share(Some(2.0)), hug()]
    );
    assert_eq!(g.rows, [fixed(64.0), share(Some(2.0))]);
    assert_eq!(g.gap, 12.0);
    // Everything the export writes for these tracks is read as it is: nothing is converted or refused.
    assert!(
        approx(&i, "g").is_empty() && lost(&i, "g").is_empty(),
        "{:?}",
        info(&i, "g")
    );
}

#[test]
fn a_grid_with_no_template_has_no_tracks_and_a_none_template_is_the_same() {
    for style in ["", "grid-template-columns:none;grid-template-rows:none"] {
        let i = grid(style);
        let g = &nodes(&i)[0];
        assert_eq!(g.layout, LayoutMode::Grid);
        assert!(g.columns.is_empty() && g.rows.is_empty(), "{style}");
        assert!(lost(&i, "g").is_empty(), "{style}: {:?}", info(&i, "g"));
    }
}

#[test]
fn a_share_of_one_is_written_as_no_share_and_other_shares_are_kept() {
    let i = grid("grid-template-columns:minmax(0,1fr) minmax(0,1.5fr) minmax(0,100fr)");
    assert_eq!(
        nodes(&i)[0].columns,
        [share(None), share(Some(1.5)), share(Some(100.0))]
    );
}

#[test]
fn a_bare_fr_auto_min_content_and_rem_are_read_and_listed_as_converted() {
    let i = grid("grid-template-columns:1fr 2fr auto min-content 10rem;font-size:16px");
    let g = &nodes(&i)[0];
    assert_eq!(
        g.columns,
        [share(None), share(Some(2.0)), hug(), hug(), fixed(160.0)]
    );
    let c = changes(&i, "g");
    assert_eq!(c.len(), 1, "{c:?}");
    assert_eq!(c[0].0, "grid-template-columns");
    assert_eq!(c[0].1, "1fr 2fr auto min-content 10rem");
    assert_eq!(
        c[0].2,
        "minmax(0,1fr) minmax(0,2fr) max-content max-content 160px"
    );
    assert!(lost(&i, "g").is_empty());
}

#[test]
fn repeat_with_a_plain_count_is_those_tracks() {
    let i = grid(
        "grid-template-columns:repeat(3,minmax(0,1fr)) 80px;grid-template-rows:repeat(2, 20px max-content)",
    );
    let g = &nodes(&i)[0];
    assert_eq!(
        g.columns,
        [share(None), share(None), share(None), fixed(80.0)]
    );
    assert_eq!(g.rows, [fixed(20.0), hug(), fixed(20.0), hug()]);
    assert!(approx(&i, "g").is_empty() && lost(&i, "g").is_empty());
}

#[test]
fn repeat_of_twenty_four_tracks_is_the_most_the_model_holds() {
    let i = grid("grid-template-columns:repeat(24,10px)");
    assert_eq!(nodes(&i)[0].columns.len(), 24);
    assert!(lost(&i, "g").is_empty());
}

#[test]
fn equal_gaps_are_one_gap_and_a_longhand_alone_is_read() {
    for (style, gap) in [
        ("gap:10px", 10.0),
        ("gap:10px 10px", 10.0),
        ("row-gap:6px;column-gap:6px", 6.0),
        ("gap:1rem;font-size:10px", 16.0),
    ] {
        let i = grid(style);
        assert_eq!(nodes(&i)[0].gap, gap, "{style}");
        assert!(lost(&i, "g").is_empty(), "{style}: {:?}", lost(&i, "g"));
    }
}

#[test]
fn gaps_that_differ_keep_the_column_gap_and_list_the_row_gap() {
    for (style, gap) in [
        ("gap:8px 20px", 20.0),
        ("row-gap:12px", 0.0),
        ("column-gap:9px", 9.0),
    ] {
        let i = grid(&format!("grid-template-columns:1fr 1fr;{style}"));
        assert_eq!(nodes(&i)[0].gap, gap, "{style}");
        assert_eq!(codes(&i, "g"), ["refused_two_gaps:row-gap"], "{style}");
    }
}

#[test]
fn in_a_grid_of_one_column_the_row_gap_is_the_gap_and_the_column_gap_shows_nowhere() {
    for style in [
        "grid-template-columns:1fr;gap:8px 20px",
        "gap:8px 20px",
        "grid-template-columns:none;gap:8px 20px",
        "grid-template-columns:repeat(1,100px);row-gap:8px",
    ] {
        let i = grid(style);
        assert_eq!(nodes(&i)[0].gap, 8.0, "{style}");
        assert!(lost(&i, "g").is_empty(), "{style}: {:?}", lost(&i, "g"));
    }
}

#[test]
fn the_items_are_aligned_by_justify_items_and_align_items() {
    for (style, align, justify) in [
        (
            "justify-items:start;align-items:start",
            Align::Start,
            Justify::Start,
        ),
        (
            "justify-items:safe center;align-items:safe end",
            Align::End,
            Justify::Center,
        ),
        (
            "justify-items:center;align-items:center",
            Align::Center,
            Justify::Center,
        ),
        (
            "justify-items:end;align-items:flex-end",
            Align::End,
            Justify::End,
        ),
        (
            "justify-items:flex-start;align-items:flex-start",
            Align::Start,
            Justify::Start,
        ),
        (
            "justify-items:stretch;align-items:normal",
            Align::Start,
            Justify::Start,
        ),
        ("", Align::Start, Justify::Start),
    ] {
        let i = grid(style);
        let g = &nodes(&i)[0];
        assert_eq!((g.align, g.justify), (align, justify), "{style}");
        assert!(lost(&i, "g").is_empty(), "{style}: {:?}", lost(&i, "g"));
    }
}

#[test]
fn an_alignment_the_model_does_not_have_is_listed_and_the_default_is_kept() {
    let i = grid("justify-items:baseline;align-items:last baseline;justify-content:center");
    let g = &nodes(&i)[0];
    assert_eq!((g.align, g.justify), (Align::Start, Justify::Start));
    let c = codes(&i, "g");
    for want in [
        "refused_not_modelled:justify-items",
        "refused_not_modelled:align-items",
        "refused_not_modelled:justify-content",
    ] {
        assert!(c.contains(&want.to_string()), "{want} in {c:?}");
    }
}

#[test]
fn free_space_between_tracks_is_refused_and_the_start_values_are_not() {
    let i = grid(
        "justify-content:start;align-content:normal;grid-auto-flow:row;grid-auto-columns:auto;grid-auto-rows:max-content",
    );
    assert!(lost(&i, "g").is_empty(), "{:?}", lost(&i, "g"));
    let i = grid("justify-content:space-between;align-content:center");
    let c = lost(&i, "g");
    assert!(
        c.contains(&"justify-content".to_string()) && c.contains(&"align-content".to_string()),
        "{c:?}"
    );
}

#[test]
fn the_other_grid_properties_stay_listed_with_the_grid_code() {
    let i = grid(
        "grid-template-areas:'a b';grid-auto-flow:column dense;grid-auto-columns:100px;grid-auto-rows:50px;grid-gap:4px",
    );
    let c = codes(&i, "g");
    for p in [
        "grid-template-areas",
        "grid-auto-flow",
        "grid-auto-columns",
        "grid-auto-rows",
        "grid-gap",
    ] {
        assert!(
            c.iter()
                .any(|x| x.starts_with("refused_grid") && x.ends_with(p)),
            "{p} in {c:?}"
        );
    }
}

#[test]
fn inline_grid_is_a_grid_that_hugs() {
    let i = run(
        "<div style=\"width:500px\"><div id=g style=\"display:inline-grid;grid-template-columns:50px 1fr\"><div style=\"width:10px;height:10px\"></div></div></div>",
    );
    let g = named(&nodes(&i), "g").clone();
    assert_eq!(g.layout, LayoutMode::Grid);
    assert_eq!(
        modes(&g),
        (
            meldframe_protocol::SizeMode::Hug,
            meldframe_protocol::SizeMode::Hug
        )
    );
}

#[test]
fn a_grid_that_holds_only_text_is_a_frame_with_the_text_in_it() {
    let ns = import_nodes(
        "<div id=g style=\"display:grid;width:200px;grid-template-columns:1fr\">hello</div>",
    );
    assert_eq!(ns.len(), 2, "{:?}", names(&ns));
    assert_eq!(ns[0].layout, LayoutMode::Grid);
    assert_eq!(ns[1].text, "hello");
}

#[test]
fn the_body_of_a_page_may_be_the_grid() {
    let i = run_css(
        "<!doctype html><html><body><div id=a style=\"height:10px\"></div><div id=b style=\"height:10px\"></div></body></html>",
        "body{margin:0;display:grid;grid-template-columns:100px 1fr;gap:4px}",
    );
    let ns = nodes(&i);
    assert_eq!(ns[0].layout, LayoutMode::Grid);
    assert_eq!(ns[0].columns, [fixed(100.0), share(None)]);
    assert_eq!(ns[0].gap, 4.0);
    assert_eq!(kids(&ns, &ns[0].id).len(), 2);
}

#[test]
fn the_style_block_and_the_style_attribute_both_reach_the_grid_and_the_attribute_wins() {
    let i = run_css(
        "<div id=g class=g style=\"grid-template-columns:50px 50px\"><div style=\"width:10px;height:10px\"></div></div>",
        "body{margin:0}.g{display:grid;width:300px;grid-template-columns:1fr;grid-template-rows:20px;gap:3px}",
    );
    let g = &nodes(&i)[0];
    assert_eq!(g.layout, LayoutMode::Grid);
    assert_eq!(g.columns, [fixed(50.0), fixed(50.0)]);
    assert_eq!(g.rows, [fixed(20.0)]);
    assert_eq!(g.gap, 3.0);
}

#[test]
fn a_grid_property_on_a_box_that_is_not_a_grid_is_still_listed() {
    let i = run(
        "<div id=a style=\"display:flex;width:100px;grid-template-columns:1fr 1fr;justify-items:center\"><div style=\"width:5px;height:5px\"></div></div>",
    );
    assert_eq!(nodes(&i)[0].layout, LayoutMode::Row);
    let c = lost(&i, "a");
    assert!(
        c.contains(&"grid-template-columns".to_string())
            && c.contains(&"justify-items".to_string()),
        "{c:?}"
    );
}
