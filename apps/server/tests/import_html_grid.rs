//! `import_html` reads CSS grid (E3.6 slice 8, `docs/import-html.md` section 13) over MCP against the real server, with
//! a real client: a grid page comes back as a grid frame with its tracks, its gap and the cells of the children that
//! say where they sit, and the result lists what was not carried (the row gap the model has no place for, a track list
//! it cannot hold) under the codes the tool text names. Nothing the file's check refuses is written.

mod import_html;
use import_html::*;
use serde_json::{Value, json};

const PAGE: &str = "<style>body{margin:0}</style><div id=g style=\"display:grid;width:300px;\
grid-template-columns:100px minmax(0,2fr);grid-template-rows:max-content;column-gap:10px;row-gap:4px;\
justify-items:center\">\
<div id=a style=\"grid-column:1 / span 2;grid-row:1;height:20px;width:40px\"></div>\
<div id=b style=\"width:50px;height:30px\"></div></div>";

fn row<'a>(body: &'a Value, name: &str) -> &'a Value {
    body["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["name"] == name)
        .unwrap_or_else(|| panic!("no row {name}: {body}"))
}

#[tokio::test]
async fn a_grid_page_becomes_a_grid_frame_with_tracks_cells_and_a_listed_loss() {
    let w = start().await;
    let c = connect(&w.h, AGENT).await;
    let r = import(&c, "grid-1", PAGE, json!({})).await;
    assert!(!r.is_error, "{}", r.body);
    assert_eq!(r.body["commands"], 3, "{}", r.body);
    let g = node(&c, row(&r.body, "g")["id"].as_str().unwrap()).await;
    assert_eq!(g["layout"], "grid", "{g}");
    assert_eq!(
        g["columns"],
        json!([{"kind": "fixed", "size": 100.0}, {"kind": "fill", "size": 2.0}]),
        "{g}"
    );
    assert_eq!(g["rows"], json!([{"kind": "hug"}]), "{g}");
    // The model has one gap: the column gap is kept and the row gap is listed.
    assert_eq!(g["gap"], 10.0, "{g}");
    assert_eq!(g["justify"], "center", "{g}");
    let lost = &row(&r.body, "g")["unsupported"];
    assert_eq!(
        lost,
        &json!([{"property": "row-gap", "value": "4px", "code": "refused_two_gaps"}])
    );
    // The child that says where it sits has a cell; the one that does not has none.
    let a = node(&c, row(&r.body, "a")["id"].as_str().unwrap()).await;
    assert_eq!(a["cell"], json!({"col": 1, "row": 1, "colSpan": 2}), "{a}");
    let b = node(&c, row(&r.body, "b")["id"].as_str().unwrap()).await;
    assert_eq!(b["cell"], Value::Null, "{b}");
    // get_tree is the whole file, and it holds the grid and its two children.
    assert_eq!(count(&tree(&c).await), 3);
}

#[tokio::test]
async fn a_track_list_the_model_cannot_hold_is_listed_and_nothing_the_check_refuses_is_written() {
    let w = start().await;
    let c = connect(&w.h, AGENT).await;
    let html = "<div id=g style=\"display:grid;width:300px;grid-template-columns:repeat(30,10px);\
grid-template-rows:20px 10%\"><div id=a style=\"grid-column:99999 / span 99999;grid-row:1;width:5px;height:5px\"></div></div>";
    let r = import(&c, "grid-2", html, json!({})).await;
    assert!(!r.is_error, "{}", r.body);
    let g = row(&r.body, "g");
    let codes: Vec<String> = g["unsupported"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            format!(
                "{}:{}",
                l["code"].as_str().unwrap(),
                l["property"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(
        codes,
        [
            "refused_too_many:grid-template-columns",
            "refused_not_modelled:grid-template-rows"
        ]
    );
    let node = node(&c, g["id"].as_str().unwrap()).await;
    assert_eq!(node["layout"], "grid");
    assert!(
        node["columns"].is_null() && node["rows"].is_null(),
        "{node}"
    );
    // The placement that does not fit is not a cell, and the call was written.
    let a = self::node(&c, row(&r.body, "a")["id"].as_str().unwrap()).await;
    assert!(a["cell"].is_null(), "{a}");
    // strict refuses the same page and writes nothing more.
    let before = tree(&c).await["seq"].clone();
    let s = import(&c, "grid-3", html, json!({"strict": true})).await;
    assert!(s.is_error, "{}", s.body);
    assert_eq!(tree(&c).await["seq"], before);
}
