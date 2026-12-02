//! The rig of the Layers panel tests: the panel in a window of its own over an app layer, with no window system. The rows are the
//! app layer's (`AppState::layers`), so what is drawn is what a shell draws.
// Each test file uses some of these.
#![allow(dead_code)]

use layers_ui_rune::layers_panel;
use meldframe_app::{Action, App};
use meldframe_protocol::Node;
use meldframe_ui_rune::bound::Theme;
use rune::{Cx, El, ElementInfo, Env, Runtime, col};

/// The actor of the window: its own changes carry no label.
pub const OWN: &str = "person:ada";

pub struct Shown {
    pub app: App,
}

pub type Rt = Runtime<Shown>;

fn view(s: &Shown, _: &mut Cx<Shown>) -> El {
    col().w_full().child(layers_panel(
        Theme::Dark,
        &s.app.state().layers,
        OWN,
        |s: &mut Shown, a| {
            s.app.dispatch(a);
        },
    ))
}

pub fn nodes(json: &str) -> Vec<Node> {
    serde_json::from_str(json).expect("the nodes parse")
}

/// A panel 260 points wide (the Layers card's width) over the file `file`.
pub fn window(file: Vec<Node>) -> Rt {
    rune::text::set_system_fonts(false);
    let mut app = App::new(OWN, "test", 1, file, 0).expect("the file loads");
    app.dispatch(Action::Connected { now_ms: 0 });
    let mut rt = Runtime::new(Shown { app }, view, (260.0, 640.0), Env::new(true, 1.0));
    settle(&mut rt);
    rt
}

/// Draw until the window is at rest: a fill springs to its colour over a few frames, and a test reads the colour it rests at.
pub fn settle(rt: &mut Rt) {
    for _ in 0..4 {
        rt.frame(0.0);
    }
    rt.settle_all();
    rt.frame(0.0);
}

pub fn act(rt: &mut Rt, action: Action) {
    rt.update(|s, _| {
        s.app.dispatch(action);
    });
    settle(rt);
}

pub fn element(rt: &Rt, key: &str) -> Option<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
}

#[track_caller]
pub fn rect(rt: &Rt, key: &str) -> [f32; 4] {
    element(rt, key)
        .unwrap_or_else(|| panic!("no element keyed {key}"))
        .rect
}

/// The text of the element keyed `key`.
pub fn text(rt: &Rt, key: &str) -> Option<String> {
    element(rt, key).and_then(|e| e.text)
}

pub fn press(rt: &mut Rt, key: &str) {
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("no element keyed {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

/// The keys of the rows (the list items) in order, top to bottom.
pub fn row_keys(rt: &Rt) -> Vec<String> {
    let mut rows: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| e.role == "listitem")
        .collect();
    rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    rows.into_iter().filter_map(|e| e.key).collect()
}

/// A page with a card in it, two children in the card, and a node under the page that has no name.
pub const FILE: &str = r##"[
  {"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560},
  {"id": "f1", "type": "frame", "name": "Card", "parentId": "root", "x": 10, "y": 10, "w": 300, "h": 200},
  {"id": "r1", "type": "rect", "name": "Box", "parentId": "f1", "x": 10, "y": 10, "w": 50, "h": 40},
  {"id": "e1", "type": "ellipse", "name": "Dot", "parentId": "f1", "x": 80, "y": 10, "w": 40, "h": 40},
  {"id": "t1", "type": "text", "name": "Title", "parentId": "root", "x": 400, "y": 10, "w": 100, "h": 30, "text": "Hi"}
]"##;
