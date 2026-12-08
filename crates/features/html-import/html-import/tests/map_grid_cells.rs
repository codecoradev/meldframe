//! The place of a child of a grid (`docs/import-html.md` section 13): `grid-column` and `grid-row` (and their
//! `-start` and `-end` longhands) as a `cell` when both axes name a line, as a span when they do not, and nothing for a
//! child that CSS places itself. What is outside the subset is listed with its code and the child is auto-placed.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod map_common;
use map_common::*;

/// The cell of the one child (`id=a`) of a two column grid whose child has `style`.
fn cell_of(style: &str) -> (Option<meldframe_protocol::Cell>, Imported) {
    let i = run(&format!(
        "<div style=\"display:grid;width:400px;grid-template-columns:100px 100px 100px\"><div id=a style=\"width:10px;height:10px;{style}\"></div></div>"
    ));
    let a = named(&nodes(&i), "a").cell;
    (a, i)
}

use html_import::map::Imported;

#[test]
fn a_child_with_both_lines_has_a_cell_and_the_spans_come_from_the_other_line() {
    for (style, want) in [
        ("grid-column:2;grid-row:3", cell(Some(2), Some(3), 1, 1)),
        (
            "grid-column:2 / span 2;grid-row:1",
            cell(Some(2), Some(1), 2, 1),
        ),
        (
            "grid-column:1 / 3;grid-row:2 / 4",
            cell(Some(1), Some(2), 2, 2),
        ),
        (
            "grid-column:2/4;grid-row:1/span 3",
            cell(Some(2), Some(1), 2, 3),
        ),
        (
            "grid-column:1;grid-row:1 / span 2",
            cell(Some(1), Some(1), 1, 2),
        ),
        // The end before the start is swapped, and the same line twice is one track.
        ("grid-column:3 / 1;grid-row:1", cell(Some(1), Some(1), 2, 1)),
        ("grid-column:2 / 2;grid-row:1", cell(Some(2), Some(1), 1, 1)),
        // A span before the end line counts back from it.
        (
            "grid-column:span 2 / 4;grid-row:1",
            cell(Some(2), Some(1), 2, 1),
        ),
        // An end line with no start is the track before it.
        (
            "grid-column:auto / 3;grid-row:auto / 2",
            cell(Some(2), Some(1), 1, 1),
        ),
        (
            "grid-column-start:2;grid-column-end:4;grid-row-start:2",
            cell(Some(2), Some(2), 2, 1),
        ),
        (
            "grid-column-end:3;grid-column-start:2;grid-row-end:span 2;grid-row-start:1",
            cell(Some(2), Some(1), 1, 2),
        ),
    ] {
        let (got, i) = cell_of(style);
        assert_eq!(got, Some(want), "{style}");
        assert!(lost(&i, "a").is_empty(), "{style}: {:?}", info(&i, "a"));
        assert!(approx(&i, "a").is_empty(), "{style}: {:?}", info(&i, "a"));
    }
}

#[test]
fn a_span_alone_is_a_cell_with_no_line_and_a_child_that_says_nothing_has_none() {
    for (style, want) in [
        ("grid-column:span 2", Some(cell(None, None, 2, 1))),
        (
            "grid-row:span 3;grid-column:auto",
            Some(cell(None, None, 1, 3)),
        ),
        (
            "grid-column:span 2;grid-row:span 2",
            Some(cell(None, None, 2, 2)),
        ),
        ("grid-column:auto / span 2", Some(cell(None, None, 2, 1))),
        ("grid-column:auto;grid-row:auto / auto", None),
        ("grid-column:span 1", None),
        ("", None),
    ] {
        let (got, i) = cell_of(style);
        assert_eq!(got, want, "{style}");
        assert!(lost(&i, "a").is_empty(), "{style}: {:?}", info(&i, "a"));
        assert!(approx(&i, "a").is_empty(), "{style}: {:?}", info(&i, "a"));
    }
}

#[test]
fn a_line_on_one_axis_only_is_dropped_and_listed_because_a_cell_needs_both() {
    for (style, want) in [
        ("grid-column:2", None),
        ("grid-column:2 / span 2", Some(cell(None, None, 2, 1))),
        (
            "grid-row:3;grid-column:span 2",
            Some(cell(None, None, 2, 1)),
        ),
    ] {
        let (got, i) = cell_of(style);
        assert_eq!(got, want, "{style}");
        let c = changes(&i, "a");
        assert_eq!(c.len(), 1, "{style}: {c:?}");
        assert!(c[0].0.starts_with("grid-"), "{style}: {c:?}");
    }
}

#[test]
fn a_cascaded_longhand_beats_an_earlier_shorthand() {
    let i = run_css(
        "<div style=\"display:grid;width:400px;grid-template-columns:100px 100px 100px\"><div id=a class=k style=\"width:10px;height:10px;grid-column-end:4\"></div></div>",
        ".k{grid-column:1 / 3;grid-row:1}",
    );
    assert_eq!(
        named(&nodes(&i), "a").cell,
        Some(cell(Some(1), Some(1), 3, 1))
    );
}

#[test]
fn a_cell_outside_the_template_is_kept_and_listed_because_a_browser_adds_a_track() {
    let i = run(
        "<div style=\"display:grid;width:400px;grid-template-columns:100px 100px\"><div id=a style=\"width:10px;height:10px;grid-column:2 / span 2;grid-row:1\"></div></div>",
    );
    assert_eq!(
        named(&nodes(&i), "a").cell,
        Some(cell(Some(2), Some(1), 2, 1))
    );
    assert_eq!(codes(&i, "a"), ["refused_implicit_track:grid-column"]);
    // The rows are not a limit: rows past the template are the model's hug rows.
    let i = run(
        "<div style=\"display:grid;width:400px;grid-template-columns:100px 100px\"><div id=a style=\"width:10px;height:10px;grid-column:1;grid-row:5\"></div></div>",
    );
    assert!(lost(&i, "a").is_empty());
}

#[test]
fn a_line_the_model_has_no_number_for_is_listed_and_the_child_is_auto_placed() {
    for (style, code) in [
        ("grid-column:-1;grid-row:1", "refused_negative:grid-column"),
        (
            "grid-column:1;grid-row:-2 / span 2",
            "refused_negative:grid-row",
        ),
        ("grid-column:0;grid-row:1", "refused_grid_line:grid-column"),
        (
            "grid-column:auto / 1;grid-row:1",
            "refused_grid_line:grid-column",
        ),
        (
            "grid-column:a / b;grid-row:1",
            "refused_grid_line:grid-column",
        ),
        (
            "grid-column:1 / span a;grid-row:1",
            "refused_grid_line:grid-column",
        ),
        (
            "grid-column:span;grid-row:1",
            "refused_grid_line:grid-column",
        ),
        (
            "grid-column:span 0;grid-row:1",
            "refused_grid_line:grid-column",
        ),
        (
            "grid-column:span -1;grid-row:1",
            "refused_grid_line:grid-column",
        ),
        (
            "grid-column:span 2 / span 3;grid-row:1",
            "refused_grid_line:grid-column",
        ),
        (
            "grid-column:1.5;grid-row:1",
            "refused_grid_line:grid-column",
        ),
        (
            "grid-column:1;grid-row:span 2 foo",
            "refused_grid_line:grid-row",
        ),
        (
            "grid-column:1 / 2 / 3;grid-row:1",
            "too_many_values:grid-column",
        ),
    ] {
        let (got, i) = cell_of(style);
        assert_eq!(got, None, "{style}");
        assert!(
            codes(&i, "a").contains(&code.to_string()),
            "{style}: {code} in {:?}",
            codes(&i, "a")
        );
    }
}

#[test]
fn lines_and_spans_over_the_models_limit_are_listed_and_never_written() {
    for style in [
        "grid-column:257;grid-row:1",
        "grid-column:1 / span 257;grid-row:1",
        "grid-column:1;grid-row:99999",
        "grid-column:span 99999",
        "grid-column:1;grid-row:1 / 300",
        "grid-row:span 4294967296",
        "grid-column:18446744073709551616;grid-row:1",
        "grid-column:99999999999999999999999999999999999999;grid-row:1",
    ] {
        let (got, i) = cell_of(style);
        assert_eq!(got, None, "{style}");
        assert!(
            codes(&i, "a")
                .iter()
                .any(|c| c.starts_with("refused_out_of_range:grid-")),
            "{style}: {:?}",
            codes(&i, "a")
        );
    }
    // The limit itself is fine.
    let (got, _) = cell_of("grid-column:256;grid-row:256 / span 256");
    assert_eq!(got, Some(cell(Some(256), Some(256), 1, 256)));
}

#[test]
fn named_placement_stays_listed() {
    let i = run(
        "<div style=\"display:grid;width:400px;grid-template-columns:100px 100px\"><div id=a style=\"width:10px;height:10px;grid-area:main\"></div><div id=b style=\"width:10px;height:10px;grid-area:1 / 2 / 3 / 4\"></div></div>",
    );
    for name in ["a", "b"] {
        assert!(
            codes(&i, name)
                .iter()
                .any(|c| c.starts_with("refused_grid:grid-area")),
            "{name}: {:?}",
            codes(&i, name)
        );
        assert_eq!(named(&nodes(&i), name).cell, None);
    }
}

#[test]
fn hostile_text_in_a_placement_is_cut_and_never_echoed_raw() {
    let evil = "a\u{202e}b\u{200b}c".repeat(40);
    let (got, i) = cell_of(&format!("grid-column:{evil}"));
    assert_eq!(got, None);
    let l = &info(&i, "a").unsupported;
    assert_eq!(l.len(), 1, "{l:?}");
    assert!(l[0].value.chars().count() <= 80, "{:?}", l[0].value);
    assert!(
        !l[0].value.contains(['\u{202e}', '\u{200b}']),
        "{:?}",
        l[0].value
    );
}

#[test]
fn a_cell_on_a_child_of_a_box_that_is_not_a_grid_is_listed() {
    let i = run(
        "<div style=\"display:flex;width:400px\"><div id=a style=\"width:10px;height:10px;grid-column:2\"></div></div>",
    );
    assert_eq!(named(&nodes(&i), "a").cell, None);
    assert!(
        lost(&i, "a").contains(&"grid-column-start".to_string())
            || lost(&i, "a").contains(&"grid-column".to_string())
    );
}
