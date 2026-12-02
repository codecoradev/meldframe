//! The rows of a report keep their keys when the export says the same thing twice for a node: `on_text` for the border and for the
//! shadow of a text, `unresolved_binding` for a fill and for a stroke, or `missing_value` with no node for two variables. A key that repeated would make
//! Rune treat two rows as one, so the second would take the first's state.

mod common;

use common::live::*;
use common::*;
use export_ui_rune::words::finding_rows;
use meldframe_app_model::ExportFinding;
use meldframe_io_core::Saved;
use meldframe_ui_rune::bound::Theme;
use serde_json::json;

fn text_with(id: &str, extra: serde_json::Value) -> meldframe_protocol::Node {
    let mut v = json!({"id": id, "type": "text", "name": id, "parentId": "f1", "x": 0, "y": 0, "text": "Hello"});
    v.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    node_of(v)
}

fn finding(code: &str, node: Option<&str>) -> ExportFinding {
    ExportFinding {
        code: code.into(),
        node: node.map(String::from),
        node_name: None,
        message: format!("{code} message"),
    }
}

/// The keys of the rows of the report of the properties the export left out, in order.
fn keys_of_rows(rt: &LiveRt) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter_map(|e| e.key)
        .filter(|k| k.starts_with("unsupported@"))
        .collect()
}
#[test]
fn the_same_finding_for_a_node_twice_is_two_rows_with_two_keys_that_the_nth_row_keeps() {
    let rows = finding_rows(&[
        finding("unresolved_binding", Some("c2")),
        finding("unresolved_binding", Some("c2")),
        finding("unresolved_binding", Some("c2")),
        finding("unresolved_binding", Some("c3")),
        finding("missing_value", None),
        finding("missing_value", None),
        // An id that looks like the ordinal of another row does not make two rows alike.
        finding("unresolved_binding", Some("c2~2")),
    ]);
    let ids: Vec<&str> = rows.iter().map(|r| r.identity.as_str()).collect();
    assert_eq!(
        ids,
        [
            "unresolved_binding:c2",
            "unresolved_binding~2:c2",
            "unresolved_binding~3:c2",
            "unresolved_binding:c3",
            "missing_value:",
            "missing_value~2:",
            "unresolved_binding:c2~2",
        ]
    );
    // A row of another node added above moves nobody's identity.
    let mut above = vec![finding("unresolved_binding", Some("c1"))];
    above.extend([
        finding("unresolved_binding", Some("c2")),
        finding("unresolved_binding", Some("c2")),
    ]);
    let ids: Vec<String> = finding_rows(&above)
        .into_iter()
        .map(|r| r.identity)
        .collect();
    assert_eq!(
        ids[1..],
        ["unresolved_binding:c2", "unresolved_binding~2:c2"]
    );
}

#[test]
fn a_text_with_a_border_and_a_shadow_draws_two_rows_with_distinct_keys_and_keeps_them_when_a_row_is_added_above()
 {
    let mut rt = live_with(
        Theme::Dark,
        vec![
            frame("f1", "Landing", 600.0, 400.0),
            text_with("t1", json!({})),
            text_with(
                "t2",
                json!({"border": {"width": 2}, "shadows": [{"blur": 4}]}),
            ),
        ],
        memory(Ok(()), Ok(Saved::Done)),
    );
    select(&mut rt, &["f1"]);
    press(&mut rt, "export-html");
    assert_eq!(
        keys_of_rows(&rt),
        ["unsupported@on_text:t2", "unsupported@on_text~2:t2"],
        "two findings, two keys"
    );
    // An agent gives t1, which comes before t2, a border: a row is added above, and the rows of t2 keep their keys.
    remote_update(
        &mut rt,
        "agent:claude",
        "t1",
        json!({"border": {"width": 2}}),
    );
    assert_eq!(
        keys_of_rows(&rt),
        [
            "unsupported@on_text:t1",
            "unsupported@on_text:t2",
            "unsupported@on_text~2:t2"
        ]
    );
}
