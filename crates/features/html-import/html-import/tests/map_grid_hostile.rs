//! Hostile grid text: a track list or a placement written to be as large as the text allows, in numbers that do not
//! fit, in letters that are not numbers. Whatever comes in, no node the check refuses is written, the lists stay
//! inside the model's bounds, nothing panics and the work stays in proportion to the text.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod map_common;
use html_import::map::Imported;
use map_common::*;
use meldframe_core::check::{Limits, check_node};

fn page(frame: &str, kid: &str) -> Imported {
    run(&format!(
        "<div id=g style=\"display:grid;width:400px;{frame}\"><div id=a style=\"width:5px;height:5px;{kid}\"></div></div>"
    ))
}

/// Every node of the import passes the check the server runs on an `addNode`.
fn every_node_is_accepted(i: &Imported, what: &str) {
    let l = Limits::default();
    for n in nodes(i) {
        check_node(&n, &l).unwrap_or_else(|e| panic!("{what}: {} refused: {e}", n.name));
    }
}

#[test]
fn a_repeat_count_that_would_make_billions_of_tracks_is_refused_without_making_them() {
    for count in [
        "25",
        "1000",
        "100000",
        "4294967296",
        "99999999999999999999999999",
    ] {
        let i = page(&format!("grid-template-columns:repeat({count},10px)"), "");
        let g = &nodes(&i)[0];
        assert!(g.columns.is_empty(), "{count}");
        assert_eq!(
            codes(&i, "g"),
            ["refused_too_many:grid-template-columns"],
            "{count}"
        );
        every_node_is_accepted(&i, count);
    }
    // A repeat of several tracks counts every one of them.
    let i = page("grid-template-columns:repeat(13,10px 10px)", "");
    assert_eq!(codes(&i, "g"), ["refused_too_many:grid-template-columns"]);
    let i = page("grid-template-columns:repeat(12,10px 10px)", "");
    assert_eq!(nodes(&i)[0].columns.len(), 24);
}

#[test]
fn ten_thousand_tracks_are_refused_and_so_is_one_track_too_many() {
    // Ten thousand tracks are 50 KB of text, past the CSS reader's own bound on a value (1,000 bytes): the declaration
    // is dropped there, and the frame has no tracks. Four hundred are within it and are refused here.
    let many = "10px ".repeat(10_000);
    let i = page(
        &format!("grid-template-columns:{many};grid-template-rows:{many}"),
        "",
    );
    assert!(nodes(&i)[0].columns.is_empty() && nodes(&i)[0].rows.is_empty());
    every_node_is_accepted(&i, "10,000");
    let many = "0 ".repeat(400);
    let i = page(
        &format!("grid-template-columns:{many};grid-template-rows:{many}"),
        "",
    );
    assert!(nodes(&i)[0].columns.is_empty() && nodes(&i)[0].rows.is_empty());
    assert_eq!(
        codes(&i, "g"),
        [
            "refused_too_many:grid-template-columns",
            "refused_too_many:grid-template-rows"
        ]
    );
    let i = page(&format!("grid-template-columns:{}", "1fr ".repeat(25)), "");
    assert_eq!(codes(&i, "g"), ["refused_too_many:grid-template-columns"]);
    let i = page(&format!("grid-template-columns:{}", "1fr ".repeat(24)), "");
    assert_eq!(nodes(&i)[0].columns.len(), 24);
    every_node_is_accepted(&i, "24");
}

#[test]
fn a_list_with_one_track_the_model_cannot_hold_is_refused_whole() {
    for (value, code) in [
        ("100px minmax(0,0.5fr)", "refused_out_of_range"),
        ("100px minmax(0,101fr)", "refused_out_of_range"),
        ("0.5fr", "refused_out_of_range"),
        ("100001px", "refused_out_of_range"),
        ("-1px", "refused_negative"),
        ("minmax(0,-1fr)", "refused_negative"),
        ("minmax(0,0fr)", "refused_out_of_range"),
        ("10%", "refused_not_modelled"),
        ("fit-content(10px)", "refused_not_modelled"),
        ("minmax(10px,1fr)", "refused_not_modelled"),
        ("minmax(0,auto)", "refused_not_modelled"),
        ("repeat(auto-fill,100px)", "refused_not_modelled"),
        ("repeat(auto-fit,minmax(0,1fr))", "refused_not_modelled"),
        ("repeat(2,repeat(2,1px))", "refused_not_modelled"),
        ("repeat(0,1px)", "refused_unreadable"),
        ("repeat(-1,1px)", "refused_unreadable"),
        ("repeat(1.5,1px)", "refused_unreadable"),
        ("repeat(2)", "refused_unreadable"),
        ("repeat(,1px)", "refused_unreadable"),
        ("[a] 1fr [b]", "refused_not_modelled"),
        ("subgrid", "refused_not_modelled"),
        ("masonry", "refused_not_modelled"),
        ("1fr, 1fr", "refused_unreadable"),
        ("NaN", "refused_unreadable"),
        ("infinityfr", "refused_unreadable"),
        ("1e999px", "refused_unreadable"),
        ("calc(100px + 1fr)", "refused_unreadable"),
        ("var(--missing)", "var_undefined"),
        ("auto auto banana", "refused_unreadable"),
    ] {
        let i = page(&format!("grid-template-columns:{value}"), "");
        assert!(nodes(&i)[0].columns.is_empty(), "{value}");
        let c = codes(&i, "g");
        assert!(
            c.iter().any(|x| x.starts_with(&format!("{code}:"))),
            "{value}: wanted {code}, got {c:?}"
        );
        every_node_is_accepted(&i, value);
    }
}

#[test]
fn a_refused_track_list_leaves_the_rest_of_the_frame_alone() {
    let i = page(
        "grid-template-columns:1fr 10%;grid-template-rows:20px;gap:6px;justify-items:center",
        "",
    );
    let g = &nodes(&i)[0];
    assert!(g.columns.is_empty());
    assert_eq!(g.rows, [fixed(20.0)]);
    assert_eq!(g.gap, 6.0);
    assert_eq!(g.justify, meldframe_protocol::Justify::Center);
}

#[test]
fn placements_that_are_not_numbers_or_do_not_fit_make_no_cell() {
    for style in [
        "grid-column:span 99999;grid-row:1",
        "grid-column:1 / span 4294967296;grid-row:1",
        "grid-column:99999999999999999999999999999999999999999999",
        "grid-column:1;grid-row:-99999",
        "grid-column:NaN;grid-row:1",
        "grid-column:infinity / 3",
        "grid-column:1e3;grid-row:1",
        "grid-column:\u{661};grid-row:\u{661}",
        "grid-column:1 / / 2",
        "grid-column:/;grid-row:/",
        "grid-column: / 2",
        "grid-column:2 /",
        "grid-column:span span 2",
        "grid-column:\u{202e}2\u{200b}",
        "grid-row:calc(1 + 1)",
        "grid-row:var(--nope)",
        "grid-area:1 / 1 / 1 / 99999",
    ] {
        let i = page("grid-template-columns:50px 50px", style);
        let a = named(&nodes(&i), "a").clone();
        assert!(a.cell.is_none(), "{style}: {:?}", a.cell);
        every_node_is_accepted(&i, style);
    }
}

#[test]
fn a_very_long_value_is_cut_in_the_list_and_costs_work_in_proportion_to_its_length() {
    let long = "a".repeat(100_000);
    let i = page(
        &format!("grid-template-columns:{long}"),
        &format!("grid-column:{long}"),
    );
    for name in ["g", "a"] {
        for l in &info(&i, name).unsupported {
            assert!(l.value.chars().count() <= 80, "{name}: {}", l.value.len());
        }
    }
    let small = page(&format!("grid-template-columns:{}", "a".repeat(1_000)), "");
    assert!(
        i.report.work <= 4 * small.report.work + 64,
        "{} against {}",
        i.report.work,
        small.report.work
    );
}

#[test]
fn hidden_characters_and_unicode_in_a_track_list_are_made_safe_in_the_list_of_losses() {
    let evil = "1fr\u{202e}\u{200b}\u{1F600} 1fr";
    let i = page(&format!("grid-template-columns:{evil}"), "");
    for l in &info(&i, "g").unsupported {
        assert!(!l.value.contains(['\u{202e}', '\u{200b}']), "{:?}", l.value);
        assert!(!l.property.contains(['\u{202e}', '\u{200b}']));
    }
    assert!(nodes(&i)[0].columns.is_empty());
}

#[test]
fn nested_grids_of_a_hostile_depth_are_read_once_each() {
    // Each level is a grid whose one child is the next; the tree builder stops at its own depth limit, and what it
    // makes is read once, not once for each level of the grid under it: the work is that of the same page in flex.
    let depth = 60;
    let page_of = |style: &str| {
        let open = format!("<div style=\"{style}\">").repeat(depth);
        let html = format!(
            "{open}<div style=\"width:5px;height:5px\"></div>{}",
            "</div>".repeat(depth)
        );
        run(&html)
    };
    let grid =
        page_of("display:grid;grid-template-columns:max-content;grid-template-rows:max-content");
    let flex = page_of("display:flex;flex-direction:column;width:max-content;height:max-content");
    assert!(nodes(&grid).len() >= depth, "{}", nodes(&grid).len());
    assert!(
        grid.report.work <= 2 * flex.report.work,
        "{} against {}",
        grid.report.work,
        flex.report.work
    );
    every_node_is_accepted(&grid, "nested");
}

#[test]
fn ninety_nine_items_in_a_grid_are_placed_where_they_say() {
    let kids: String = (0..99)
        .map(|n| {
            format!(
                "<div style=\"width:3px;height:3px;grid-column:{};grid-row:{}\"></div>",
                n % 3 + 1,
                n / 3 + 1
            )
        })
        .collect();
    let i = run(&format!(
        "<div style=\"display:grid;width:90px;grid-template-columns:repeat(3,30px)\">{kids}</div>"
    ));
    let ns = nodes(&i);
    assert_eq!(ns.len(), 100);
    assert_eq!(ns[99].cell, Some(cell(Some(3), Some(33), 1, 1)));
    every_node_is_accepted(&i, "99 items");
}
