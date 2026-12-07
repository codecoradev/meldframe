//! The Properties panel through the editor root's window (E8.3.12, the Rune counterpart of `packages/web-panels/scripts/properties-e2e.mjs`
//! and `properties-fields-e2e.mjs`): each field and control of the sections acts through a press or typed text, the node is read back
//! from the app layer (the file as the shell holds it: no server answers here), and one undo brings the old value back. The panel's own
//! rules are `properties-ui-rune/tests`; the sections follow the kind of node, a draft stays with its node, an invalid text is put back
//! and an agent's change shows in the field. Headless on Linux with the real app layer: no server, no GPU, no macOS window.

use meldframe_app::Action;
use meldframe_desktop::editor::Root;
use meldframe_desktop::headless;
use meldframe_protocol::Node;
use rune::Key;
use serde_json::{Value, json};

#[allow(dead_code)]
mod common;
use common::design::*;
use common::parity::*;

/// A page with a row frame (border, shadow, gap, padding), a kid in the row, a rectangle with a gradient, a text, and a node bound to
/// two variables of the window's file (`round` is a number).
fn file() -> Vec<Node> {
    serde_json::from_value(json!([
        {"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 600, "h": 400, "fill": "#ffffff"},
        {"id": "row", "type": "frame", "name": "Row", "parentId": "root", "x": 10, "y": 10, "w": 300, "h": 100, "fill": "#eeeeee",
         "layout": "row", "gap": 8, "padding": 8,
         "border": {"width": 2, "color": "#112233", "position": "inside"},
         "shadows": [{"x": 1, "y": 2, "blur": 3, "spread": 0, "color": "#00000040"}]},
        {"id": "kid", "type": "rect", "name": "Kid", "parentId": "row", "w": 60, "h": 40, "fill": "#335577"},
        {"id": "grad", "type": "rect", "name": "Grad", "parentId": "root", "x": 10, "y": 150, "w": 80, "h": 60, "fill": "#335577",
         "gradient": {"kind": "linear", "angle": 90,
            "stops": [{"pos": 0, "color": "#112233"}, {"pos": 0.5, "color": "#445566"}, {"pos": 1, "color": "#ffffff"}]}},
        {"id": "txt", "type": "text", "name": "Text", "parentId": "root", "x": 10, "y": 250, "w": 200, "h": 40, "fill": "#000000",
         "text": "Hello", "fontSize": 20},
        {"id": "bnd", "type": "rect", "name": "Bound", "parentId": "root", "x": 200, "y": 150, "w": 80, "h": 60, "fill": "#335577",
         "opacity": {"var": "round"}, "radius": {"var": "round"}},
        {"id": "plain", "type": "rect", "name": "Plain", "parentId": "root", "x": 300, "y": 150, "w": 80, "h": 60, "fill": "#335577"}
    ]))
    .expect("the nodes parse")
}

/// Tall enough that every section of a frame is on screen (the card scrolls in a real window, and a press is at the place the tree
/// reports): the Shadow section of a frame with a border is below 2,000 points.
const SIZE: (f32, f32) = (1440.0, 3000.0);

fn open(select: &str) -> Rt {
    let ids = vec![select.to_owned()];
    let mut rt = headless::runtime_of(Root::Editor, SIZE, move || state_of(file(), ids.clone()));
    settle(&mut rt);
    rt
}

fn select(rt: &mut Rt, id: &str) {
    act(
        rt,
        vec![Action::Select {
            ids: vec![id.to_owned()],
        }],
    );
}

fn value_of(rt: &Rt, id: &str) -> Value {
    serde_json::to_value(node(rt, id).expect("the node")).expect("data")
}

/// Type `text` in the field keyed `field` and commit it with Return.
fn type_in(rt: &mut Rt, field: &str, text: &str) {
    enter(rt, field, text);
    press(rt, Key::Enter);
}

/// Act on a control, read the node back, take one undo and read it again: the value changed to `want` and came back to what it was.
/// The undo is the bar's button, which does not depend on where the focus is (a field keeps Control and Z for its own text).
#[track_caller]
fn step(
    rt: &mut Rt,
    id: &str,
    read: impl Fn(&Value) -> Value,
    want: Value,
    act: impl FnOnce(&mut Rt),
) {
    let before = read(&value_of(rt, id));
    assert_ne!(before, want, "the step must change the value");
    let sent = ops(rt).len();
    act(rt);
    assert_eq!(read(&value_of(rt, id)), want, "the file has the new value");
    assert!(ops(rt).len() > sent, "an op went to the transport");
    click(rt, "undo");
    assert_eq!(
        read(&value_of(rt, id)),
        before,
        "one undo brings back {before}"
    );
}

fn at(key: &'static str) -> impl Fn(&Value) -> Value {
    move |v| v[key].clone()
}

fn border(key: &'static str) -> impl Fn(&Value) -> Value {
    move |v| v["border"][key].clone()
}

fn shadow0(key: &'static str) -> impl Fn(&Value) -> Value {
    move |v| v["shadows"][0][key].clone()
}

fn gradient(key: &'static str) -> impl Fn(&Value) -> Value {
    move |v| v["gradient"][key].clone()
}

// ---- properties-e2e: the panel as a whole -------------------------------------------------------------------------------------

#[test]
fn fields_send_what_is_typed_the_name_a_position_and_an_opacity_in_percent() {
    let mut rt = open("plain");
    step(&mut rt, "plain", at("name"), json!("Card"), |rt| {
        type_in(rt, "prop-name", "Card")
    });
    step(&mut rt, "plain", at("x"), json!(321.0), |rt| {
        type_in(rt, "prop-x", "321")
    });
    step(&mut rt, "plain", at("y"), json!(222.0), |rt| {
        type_in(rt, "prop-y", "222")
    });
    // The opacity is typed as a percentage and the file holds it from 0 to 1.
    assert_eq!(shown(&rt, "prop-opacity"), "100");
    step(&mut rt, "plain", at("opacity"), json!(0.4), |rt| {
        type_in(rt, "prop-opacity", "40")
    });
    assert_eq!(
        shown(&rt, "prop-opacity"),
        "100",
        "and the undo shows the field again"
    );
}

#[test]
fn a_value_the_file_does_not_take_sends_nothing_and_the_field_shows_the_files_value() {
    let mut rt = open("plain");
    let before = ops(&rt).len();
    for (field, text, was) in [
        ("prop-w", "abc", "80"),
        ("prop-w", "0", "80"),
        ("prop-opacity", "101", "100"),
        ("prop-opacity", "-5", "100"),
    ] {
        type_in(&mut rt, field, text);
        assert_eq!(ops(&rt).len(), before, "{field} {text}: no op");
        assert_eq!(
            shown(&rt, field),
            was,
            "{field} {text}: the file's value is shown again"
        );
    }
    assert_eq!(value_of(&rt, "plain")["w"], 80.0);
    assert_eq!(value_of(&rt, "plain")["opacity"], 1.0);
    // The positive control: a text the file takes is sent.
    type_in(&mut rt, "prop-w", "90");
    assert_eq!(ops(&rt).len(), before + 1);
    assert_eq!(value_of(&rt, "plain")["w"], 90.0);
}

#[test]
fn escape_puts_the_value_back_and_a_field_is_new_for_the_next_node() {
    let mut rt = open("plain");
    enter(&mut rt, "prop-name", "Draft");
    assert_eq!(shown(&rt, "prop-name"), "Draft");
    press(&mut rt, Key::Escape);
    assert_eq!(
        shown(&rt, "prop-name"),
        "Plain",
        "Escape put the node's name back"
    );
    assert!(ops(&rt).is_empty(), "and sent nothing");
    // An uncommitted draft does not reach the next node.
    enter(&mut rt, "prop-name", "Stray");
    select(&mut rt, "kid");
    assert_eq!(
        shown(&rt, "prop-name"),
        "Kid",
        "the field shows the next node"
    );
    assert!(ops(&rt).is_empty());
    assert_eq!(value_of(&rt, "plain")["name"], "Plain");
    assert_eq!(value_of(&rt, "kid")["name"], "Kid");
}

#[test]
fn the_sections_follow_the_kind_of_node() {
    let has = |rt: &Rt, key: &str| element(rt, key).is_some();
    let row = open("row");
    assert!(
        has(&row, "prop-gap") && has(&row, "prop-padding") && has(&row, "prop-layout"),
        "a frame has the layout"
    );
    assert!(
        has(&row, "prop-border-width") && has(&row, "prop-shadow-0"),
        "its border and shadow"
    );
    assert!(
        !has(&row, "weight") && !has(&row, "prop-fontSize"),
        "and no text section"
    );
    let text = open("txt");
    assert!(
        has(&text, "prop-fontSize") && has(&text, "weight"),
        "a text has the text section"
    );
    assert!(
        !has(&text, "prop-gap") && !has(&text, "prop-layout"),
        "and no layout"
    );
    let kid = open("kid");
    assert!(
        has(&kid, "prop-margin-top") && has(&kid, "prop-absolute"),
        "a child of a row has margins and Absolute"
    );
    let plain = open("plain");
    assert!(
        !has(&plain, "prop-margin-top") && !has(&plain, "prop-absolute"),
        "a node on the page has neither"
    );
}

#[test]
fn the_layout_direction_clip_content_and_the_shadow_buttons_change_the_node_and_one_undo_brings_it_back()
 {
    let mut rt = open("row");
    step(&mut rt, "row", at("layout"), json!("column"), |rt| {
        click(rt, "prop-layout-column")
    });
    let clip = value_of(&rt, "row")
        .get("clip")
        .cloned()
        .unwrap_or(json!(false));
    step(
        &mut rt,
        "row",
        |v| v.get("clip").cloned().unwrap_or(json!(false)),
        json!(!clip.as_bool().unwrap_or(false)),
        |rt| click(rt, "prop-clip"),
    );
    step(
        &mut rt,
        "row",
        |v| json!(v["shadows"].as_array().map_or(0, Vec::len)),
        json!(2),
        |rt| click(rt, "prop-shadow-add"),
    );
    step(
        &mut rt,
        "row",
        |v| json!(v["shadows"].as_array().map_or(0, Vec::len)),
        json!(0),
        |rt| click(rt, "prop-shadow-0-remove"),
    );
}

#[test]
fn the_fields_follow_a_change_of_an_agent() {
    let mut rt = open("plain");
    act(
        &mut rt,
        vec![from_another_actor(
            1,
            patch(
                "plain",
                meldframe_protocol::NodePatch {
                    name: Some("By agent".into()),
                    w: Some(150.0),
                    ..Default::default()
                },
            ),
        )],
    );
    assert_eq!(shown(&rt, "prop-name"), "By agent");
    assert_eq!(shown(&rt, "prop-w"), "150");
}

// ---- properties-fields-e2e: each control, read back and undone once ------------------------------------------------------------

#[test]
fn a_row_frame_gap_padding_all_sides_and_one_side_align_and_justify() {
    let mut rt = open("row");
    step(&mut rt, "row", at("gap"), json!(20.0), |rt| {
        type_in(rt, "prop-gap", "20")
    });
    step(&mut rt, "row", at("padding"), json!(12.0), |rt| {
        type_in(rt, "prop-padding", "12")
    });
    for (side, key) in [
        ("top", "padT"),
        ("right", "padR"),
        ("bottom", "padB"),
        ("left", "padL"),
    ] {
        step(
            &mut rt,
            "row",
            |v| v.get(key).cloned().unwrap_or(Value::Null),
            json!(30.0),
            |rt| type_in(rt, &format!("prop-padding-{side}"), "30"),
        );
    }
    step(&mut rt, "row", at("align"), json!("center"), |rt| {
        click(rt, "prop-align-center")
    });
    step(&mut rt, "row", at("justify"), json!("between"), |rt| {
        click(rt, "prop-justify-between")
    });
}

#[test]
fn a_node_in_a_row_sizing_margins_absolute_position_and_the_corner_radius() {
    let mut rt = open("kid");
    step(&mut rt, "kid", at("sw"), json!("hug"), |rt| {
        click(rt, "prop-sw-hug")
    });
    step(&mut rt, "kid", at("sh"), json!("fill"), |rt| {
        click(rt, "prop-sh-fill")
    });
    for (side, key) in [
        ("top", "marT"),
        ("right", "marR"),
        ("bottom", "marB"),
        ("left", "marL"),
    ] {
        step(&mut rt, "kid", at(key), json!(9.0), |rt| {
            type_in(rt, &format!("prop-margin-{side}"), "9")
        });
    }
    step(&mut rt, "kid", at("absolute"), json!(true), |rt| {
        click(rt, "prop-absolute")
    });
    step(&mut rt, "kid", at("radius"), json!(12.0), |rt| {
        type_in(rt, "prop-radius", "12")
    });
}

#[test]
fn a_gradient_the_type_the_angle_the_colour_and_position_of_a_stop_add_stop_and_remove_stop() {
    let mut rt = open("grad");
    step(
        &mut rt,
        "grad",
        |v| v["gradient"]["kind"].clone(),
        json!("radial"),
        |rt| click(rt, "prop-fill-type-radial"),
    );
    step(&mut rt, "grad", gradient("angle"), json!(45.0), |rt| {
        type_in(rt, "prop-gradient-angle", "45")
    });
    step(
        &mut rt,
        "grad",
        |v| v["gradient"]["stops"][0]["color"].clone(),
        json!("#abcdef"),
        |rt| type_in(rt, "prop-gradient-0-color", "#abcdef"),
    );
    step(
        &mut rt,
        "grad",
        |v| v["gradient"]["stops"][1]["pos"].clone(),
        json!(0.25),
        |rt| type_in(rt, "prop-gradient-1-pos", "25"),
    );
    let count = |v: &Value| json!(v["gradient"]["stops"].as_array().map_or(0, Vec::len));
    step(&mut rt, "grad", count, json!(4), |rt| {
        click(rt, "prop-gradient-add")
    });
    step(&mut rt, "grad", count, json!(2), |rt| {
        click(rt, "prop-gradient-0-remove")
    });
}

#[test]
fn the_border_width_colour_and_position_and_the_shadow_x_y_spread_blur_and_colour() {
    let mut rt = open("row");
    step(&mut rt, "row", border("width"), json!(3.0), |rt| {
        type_in(rt, "prop-border-width", "3")
    });
    step(&mut rt, "row", border("color"), json!("#ff0000"), |rt| {
        type_in(rt, "prop-border-color", "#ff0000")
    });
    step(&mut rt, "row", border("position"), json!("outside"), |rt| {
        click(rt, "prop-border-position-outside")
    });
    for (field, key, text, want) in [
        ("x", "x", "7", json!(7.0)),
        ("y", "y", "6", json!(6.0)),
        ("spread", "spread", "2", json!(2.0)),
        ("blur", "blur", "9", json!(9.0)),
        ("color", "color", "#00ff0080", json!("#00ff0080")),
    ] {
        step(&mut rt, "row", shadow0(key), want, |rt| {
            type_in(rt, &format!("prop-shadow-0-{field}"), text)
        });
    }
}

#[test]
fn a_text_the_font_size_and_the_height_and_y_of_a_node_that_is_free() {
    let mut rt = open("txt");
    step(&mut rt, "txt", at("h"), json!(50.0), |rt| {
        type_in(rt, "prop-h", "50")
    });
    step(&mut rt, "txt", at("y"), json!(260.0), |rt| {
        type_in(rt, "prop-y", "260")
    });
    step(&mut rt, "txt", at("fontSize"), json!(30.0), |rt| {
        type_in(rt, "prop-fontSize", "30")
    });
}

#[test]
fn the_bind_buttons_of_the_opacity_and_the_radius_bind_through_a_row_of_the_picker_and_one_undo_frees_the_field()
 {
    let mut rt = open("kid");
    for field in ["opacity", "radius"] {
        step(
            &mut rt,
            "kid",
            move |v| json!(v[field].is_object()),
            json!(true),
            |rt| {
                click(rt, &format!("prop-{field}-bind"));
                click(rt, "picker-row-round");
            },
        );
    }
}

#[test]
fn detach_on_the_opacity_chip_and_on_the_radius_chip_makes_the_value_a_literal_and_one_undo_binds_it_again()
 {
    let mut rt = open("bnd");
    assert!(
        element(&rt, "prop-opacity-bound").is_some(),
        "the opacity is a chip"
    );
    assert!(
        element(&rt, "prop-radius-bound").is_some(),
        "the corner radius is a chip"
    );
    for field in ["opacity", "radius"] {
        step(
            &mut rt,
            "bnd",
            move |v| json!(v[field].is_object()),
            json!(false),
            |rt| click(rt, &format!("prop-{field}-detach")),
        );
    }
}
