//! The grid controls of the panel against the real app layer (E3.6 slice 7, the Rune half): Grid in the layout direction, the lists of
//! columns and rows, the Cell group of a child and the notes of the app layer for a grid, in the headless runtime. Every press is the
//! app layer's `Property` and every typed number is `Action::Typed`: no number is parsed here, and one edit is one undo step.

mod common;

use common::gridkit::*;
use common::*;
use meldframe_app::Action;
use meldframe_protocol::{Track, TrackKind};
use meldframe_ui_rune::bound::Theme;
use rune::Key;
use serde_json::{Value, json};

fn grid() -> Rt {
    window(nodes(GRID_FILE), &["cards"], Theme::Dark)
}

fn track(kind: TrackKind, size: Option<f64>) -> Track {
    Track { kind, size }
}

fn size_field(axis: &str, index: usize) -> Value {
    json!({"type": "trackSize", "axis": axis, "index": index})
}

/// The radio of a group that is chosen, by the key of the segment.
fn chosen(rt: &Rt, group: &str, options: &[&str]) -> Vec<String> {
    options
        .iter()
        .filter(|o| checked(rt, &format!("{group}-{o}")))
        .map(|o| (*o).to_owned())
        .collect()
}

#[test]
fn grid_is_the_fourth_choice_of_the_direction_and_choosing_it_is_one_set_property() {
    let mut rt = window(nodes(FILE), &["even"], Theme::Dark);
    assert_eq!(
        chosen(&rt, "prop-layout", &["free", "row", "column", "grid"]),
        ["column"]
    );
    // A column has no track lists, and a grid has them.
    assert!(element(&rt, "prop-column-add").is_none());
    click(&mut rt, "prop-layout-grid");
    assert_eq!(
        sent_json(&rt),
        [set("even", json!({"property": "layout", "value": "grid"}))]
    );
    assert_eq!(steps(&rt), 1);
    assert_eq!(
        chosen(&rt, "prop-layout", &["free", "row", "column", "grid"]),
        ["grid"]
    );
    assert!(element(&rt, "prop-column-add").is_some());
    assert!(element(&rt, "prop-row-add").is_some());
    // The same choice again is no action.
    let sent = rt.state.sent.len();
    click(&mut rt, "prop-layout-grid");
    assert_eq!(rt.state.sent.len(), sent);
    act(&mut rt, Action::Undo {});
    assert!(element(&rt, "prop-column-add").is_none());
}

#[test]
fn a_block_for_each_track_shows_its_kind_and_its_size_or_share_and_a_hug_track_has_none() {
    let rt = grid();
    for (key, title, hint) in [
        ("grid-columns", "Columns", "Column"),
        ("grid-rows", "Rows", "Row"),
    ] {
        let g = must(&rt, key);
        assert_eq!((g.role, g.label.as_deref()), ("group", Some(title)));
        assert_eq!(
            must(&rt, &format!("prop-{}-0", hint.to_lowercase()))
                .label
                .as_deref(),
            Some(format!("{hint} 1").as_str())
        );
    }
    assert_eq!(
        chosen(&rt, "prop-column-0-kind", &["fixed", "fill", "hug"]),
        ["fixed"]
    );
    assert_eq!(
        chosen(&rt, "prop-column-1-kind", &["fixed", "fill", "hug"]),
        ["fill"]
    );
    assert_eq!(
        chosen(&rt, "prop-column-2-kind", &["fixed", "fill", "hug"]),
        ["hug"]
    );
    assert_eq!(
        chosen(&rt, "prop-row-0-kind", &["fixed", "fill", "hug"]),
        ["fixed"]
    );
    assert_eq!(shown(&rt, "column-0-size"), "100");
    assert_eq!(shown(&rt, "column-1-size"), "3");
    assert_eq!(shown(&rt, "row-0-size"), "40");
    assert_eq!(
        input(&rt, "column-0-size").label.as_deref(),
        Some("Column 1 size")
    );
    assert_eq!(
        input(&rt, "column-1-size").label.as_deref(),
        Some("Column 2 share")
    );
    assert!(
        element(&rt, "prop-column-2-size").is_none(),
        "a hug track has no size"
    );
    assert!(element(&rt, "prop-column-3").is_none());
}

#[test]
fn a_grid_with_no_tracks_written_says_what_it_has_and_adds_a_fill_track() {
    let mut rt = window(nodes(GRID_FILE), &["bare"], Theme::Dark);
    assert!(element(&rt, "prop-column-0").is_none());
    assert!(element(&rt, "columns-hint").is_some());
    assert!(element(&rt, "rows-hint").is_some());
    click(&mut rt, "prop-column-add");
    assert_eq!(
        sent_json(&rt),
        [set(
            "bare",
            json!({"property": "addTrack", "value": {"axis": "width"}})
        )]
    );
    assert_eq!(props(&rt).columns, [track(TrackKind::Fill, None)]);
    assert!(element(&rt, "columns-hint").is_none());
    assert_eq!(shown(&rt, "column-0-size"), "");
    assert_eq!(steps(&rt), 1);
    click(&mut rt, "prop-row-add");
    assert_eq!(props(&rt).rows, [track(TrackKind::Fill, None)]);
}

#[test]
fn add_stops_at_the_limit_of_the_app_layer_and_is_disabled_there() {
    let columns: Vec<Value> = (0..24).map(|_| json!({"kind": "fill"})).collect();
    let file = json!([
        {"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560},
        {"id": "wide", "type": "frame", "name": "Wide", "parentId": "root", "w": 400, "h": 100,
         "layout": "grid", "columns": columns}
    ]);
    let mut rt = window(nodes(&file.to_string()), &["wide"], Theme::Dark);
    assert_eq!(props(&rt).columns.len(), props(&rt).max_tracks);
    assert!(
        !must(&rt, "prop-column-add").focusable,
        "disabled at the limit"
    );
    assert!(
        must(&rt, "prop-row-add").focusable,
        "the rows have their own count"
    );
    click(&mut rt, "prop-column-add");
    assert!(rt.state.sent.is_empty(), "and sends nothing");
    // The app layer is the authority: asked anyway, it refuses and writes nothing.
    act(
        &mut rt,
        Action::SetProperty {
            id: "wide".into(),
            property: meldframe_app::Property::AddTrack {
                axis: meldframe_app::Axis::Width,
            },
        },
    );
    assert_eq!(refusals(&mut rt), ["limit"]);
    assert_eq!(props(&rt).columns.len(), 24);
}

#[test]
fn remove_sends_the_remove_of_its_own_track_and_the_blocks_follow_the_app_layer() {
    let mut rt = grid();
    click(&mut rt, "prop-column-1-remove");
    assert_eq!(
        sent_json(&rt),
        [set(
            "cards",
            json!({"property": "removeTrack", "value": {"axis": "width", "index": 1}})
        )]
    );
    assert_eq!(
        props(&rt).columns,
        [
            track(TrackKind::Fixed, Some(100.0)),
            track(TrackKind::Hug, None)
        ]
    );
    assert!(element(&rt, "prop-column-2").is_none());
    assert_eq!(steps(&rt), 1);
    act(&mut rt, Action::Undo {});
    assert_eq!(props(&rt).columns.len(), 3);
}

#[test]
fn the_focus_stays_on_the_place_of_a_removed_track_and_goes_to_add_when_the_last_one_went() {
    let mut rt = grid();
    click(&mut rt, "prop-column-0-remove");
    assert_eq!(
        focused(&rt).and_then(|e| e.key).as_deref(),
        Some("prop-column-0-remove"),
        "the next track took its place"
    );
    // Two columns are left: remove the last one.
    click(&mut rt, "prop-column-1-remove");
    assert_eq!(props(&rt).columns.len(), 1);
    assert_eq!(
        focused(&rt).and_then(|e| e.key).as_deref(),
        Some("prop-column-add")
    );
    // The rows may go to none: the focus is on Add row.
    click(&mut rt, "prop-row-0-remove");
    assert!(props(&rt).rows.is_empty());
    assert_eq!(
        focused(&rt).and_then(|e| e.key).as_deref(),
        Some("prop-row-add")
    );
}

#[test]
fn the_only_column_cannot_be_removed_and_the_app_layer_refuses_it_when_asked() {
    let mut rt = grid();
    click(&mut rt, "prop-column-0-remove");
    click(&mut rt, "prop-column-0-remove");
    assert_eq!(props(&rt).columns.len(), 1);
    let button = must(&rt, "prop-column-0-remove");
    assert!(
        !button.focusable || button.inert,
        "disabled with one column left"
    );
    rt.state.sent.clear();
    click(&mut rt, "prop-column-0-remove");
    assert!(rt.state.sent.is_empty());
    act(
        &mut rt,
        Action::SetProperty {
            id: "cards".into(),
            property: meldframe_app::Property::RemoveTrack {
                axis: meldframe_app::Axis::Width,
                index: 0,
            },
        },
    );
    assert!(refusals(&mut rt).contains(&"min_tracks".to_owned()));
    assert_eq!(props(&rt).columns.len(), 1);
}

#[test]
fn a_typed_size_is_one_typed_action_and_one_undo_step_and_a_bad_text_is_refused_and_put_back() {
    let mut rt = grid();
    enter(&mut rt, "column-0-size", "120");
    press_key(&mut rt, Key::Enter);
    assert_eq!(
        sent_json(&rt),
        [typed("cards", size_field("width", 0), "120")]
    );
    assert_eq!(props(&rt).columns[0], track(TrackKind::Fixed, Some(120.0)));
    assert_eq!(shown(&rt, "column-0-size"), "120");
    assert_eq!(steps(&rt), 1);
    // A share, on the rows' axis too.
    enter(&mut rt, "column-1-size", "5");
    press_key(&mut rt, Key::Enter);
    enter(&mut rt, "row-0-size", "64.5");
    press_key(&mut rt, Key::Enter);
    assert_eq!(props(&rt).columns[1], track(TrackKind::Fill, Some(5.0)));
    assert_eq!(props(&rt).rows[0], track(TrackKind::Fixed, Some(64.5)));
    assert_eq!(steps(&rt), 3);
    // A text that is no number is the app layer's to refuse: the field shows the track's size again and nothing was written.
    rt.state.app.take_events();
    enter(&mut rt, "column-0-size", "abc");
    press_key(&mut rt, Key::Enter);
    assert_eq!(refusals(&mut rt), ["invalid_value"]);
    assert_eq!(shown(&rt, "column-0-size"), "120");
    assert_eq!(steps(&rt), 3);
    // A share under 1 is refused too, and the same size again is no step.
    enter(&mut rt, "column-1-size", "0");
    press_key(&mut rt, Key::Enter);
    assert_eq!(refusals(&mut rt), ["invalid_value"]);
    enter(&mut rt, "column-0-size", "120");
    press_key(&mut rt, Key::Enter);
    assert_eq!(steps(&rt), 3);
    act(&mut rt, Action::Undo {});
    assert_eq!(props(&rt).rows[0], track(TrackKind::Fixed, Some(40.0)));
}

#[test]
fn a_kind_is_one_set_property_and_the_size_field_follows_the_kind_the_app_layer_made() {
    let mut rt = grid();
    click(&mut rt, "prop-column-0-kind-hug");
    assert_eq!(
        sent_json(&rt),
        [set(
            "cards",
            json!({"property": "trackKind", "value": {"axis": "width", "index": 0, "kind": "hug"}})
        )]
    );
    assert_eq!(props(&rt).columns[0], track(TrackKind::Hug, None));
    assert!(element(&rt, "prop-column-0-size").is_none());
    // Hug to fixed: the app layer gives the size its kind takes, and the field shows it.
    click(&mut rt, "prop-column-0-kind-fixed");
    let given = props(&rt).columns[0];
    assert_eq!(given.kind, TrackKind::Fixed);
    assert_eq!(
        shown(&rt, "column-0-size"),
        format!("{}", given.size.unwrap())
    );
    // Fixed to fill: it is a share now, and none was written.
    click(&mut rt, "prop-column-0-kind-fill");
    assert_eq!(props(&rt).columns[0], track(TrackKind::Fill, None));
    assert_eq!(shown(&rt, "column-0-size"), "");
    assert_eq!(
        input(&rt, "column-0-size").label.as_deref(),
        Some("Column 1 share")
    );
    assert_eq!(steps(&rt), 3);
    // The kind the track has is no action.
    let sent = rt.state.sent.len();
    click(&mut rt, "prop-column-0-kind-fill");
    assert_eq!(rt.state.sent.len(), sent);
}

#[test]
fn the_arrow_keys_move_the_kind_of_a_track_as_they_do_in_every_segmented_control() {
    let mut rt = grid();
    click(&mut rt, "prop-column-1-kind-fill");
    press_key(&mut rt, Key::Right);
    assert_eq!(props(&rt).columns[1], track(TrackKind::Hug, None));
    press_key(&mut rt, Key::Home);
    assert_eq!(props(&rt).columns[1].kind, TrackKind::Fixed);
}

#[test]
fn a_grid_places_its_children_by_direction_and_does_not_offer_between() {
    let rt = grid();
    assert_eq!(
        must(&rt, "align-caption").text.as_deref(),
        Some("Align, vertical")
    );
    assert_eq!(
        must(&rt, "justify-caption").text.as_deref(),
        Some("Justify, horizontal")
    );
    for (group, name, n) in [
        ("prop-align", "Align children, vertical", 3),
        ("prop-justify", "Justify children, horizontal", 3),
    ] {
        let g = a11y(&rt, group);
        assert_eq!(g["name"], name);
        let radios = g["children"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["role"] == "radio-button")
            .count();
        assert_eq!(radios, n, "{group}");
    }
    assert!(element(&rt, "prop-justify-between").is_none());
    // A frame that already says between shows no segment chosen and the note says why.
    let rt = window(nodes(GRID_FILE), &["between"], Theme::Dark);
    assert!(chosen(&rt, "prop-justify", &["start", "center", "end"]).is_empty());
    // A flow keeps its four and its words.
    let rt = window(nodes(FILE), &["row"], Theme::Dark);
    assert_eq!(must(&rt, "align-caption").text.as_deref(), Some("Align"));
    assert!(element(&rt, "prop-justify-between").is_some());
}

#[test]
fn the_gap_and_the_padding_of_a_grid_are_the_fields_of_a_flow() {
    let mut rt = grid();
    assert_eq!(shown(&rt, "gap"), "8");
    assert_eq!(shown(&rt, "padding"), "4");
    enter(&mut rt, "gap", "12");
    press_key(&mut rt, Key::Enter);
    assert_eq!(
        sent_json(&rt),
        [typed("cards", json!({"type": "gap"}), "12")]
    );
    assert_eq!(props(&rt).gap, 12.0);
}

#[test]
fn another_actors_change_to_a_track_shows_in_the_list_and_a_draft_does_not_follow_a_removed_track()
{
    let mut rt = grid();
    // A draft that was never committed.
    enter(&mut rt, "column-0-size", "77");
    // The track is replaced from outside (the same app layer path an agent's change takes) before the field is left.
    rt.update(|s, _| {
        s.dispatch(Action::SetProperty {
            id: "cards".into(),
            property: meldframe_app::Property::TrackKind {
                axis: meldframe_app::Axis::Width,
                index: 0,
                kind: TrackKind::Hug,
            },
        });
    });
    settle(&mut rt);
    assert!(element(&rt, "prop-column-0-size").is_none());
    assert_eq!(
        chosen(&rt, "prop-column-0-kind", &["fixed", "fill", "hug"]),
        ["hug"]
    );
}
