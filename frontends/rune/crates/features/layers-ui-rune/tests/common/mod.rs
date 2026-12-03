//! The rig of the Layers panel tests: the panel in a window of its own over an app layer, with no window system. The rows are the
//! app layer's (`AppState::layers`), so what is drawn is what a shell draws.
// Each test file uses some of these.
#![allow(dead_code)]

use layers_ui_rune::{Follow, layers_panel};
use meldframe_app::{Action, App};
use meldframe_protocol::Node;
use meldframe_ui_rune::bound::Theme;
use rune::{Cx, El, ElementInfo, Env, Runtime, col};

/// The actor of the window: its own changes carry no label.
pub const OWN: &str = "person:ada";

/// The Layers card's width and a window as high as the smallest layout leaves it.
pub const SIZE: (f32, f32) = (260.0, 640.0);

pub struct Shown {
    pub app: App,
    /// What the shell holds for the panel: which selection the list has already followed.
    pub follow: Follow,
}

pub type Rt = Runtime<Shown>;

/// The panel sits in a scroll viewport as the editor layout's card body is one: the window is the viewport.
fn view(s: &Shown, _: &mut Cx<Shown>) -> El {
    col()
        .key("scroll")
        .w_full()
        .h_full()
        .scroll(Default::default())
        .child(layers_panel(
            Theme::Dark,
            s,
            |s: &Shown| s.app.state().layers.as_slice(),
            |_: &Shown| OWN,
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
    let follow = Follow::default();
    let mut rt = Runtime::new(Shown { app, follow }, view, SIZE, Env::new(true, 1.0));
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

/// An action of the app layer, then what the shell does after every dispatch: the list follows a selection that changed.
pub fn act(rt: &mut Rt, action: Action) {
    rt.update(|s, tx| {
        s.app.dispatch(action);
        s.follow.reveal(&s.app.state().selection, tx);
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

/// A flat file of `n` rectangles on the page, `n0` first: the app layer lists the front one, the last, first.
pub fn flat(n: usize) -> Vec<Node> {
    let mut json = String::with_capacity(n * 90);
    json.push('[');
    for i in 0..n {
        if i > 0 {
            json.push(',');
        }
        json.push_str(&format!(
            r#"{{"id":"n{i}","type":"rect","name":"Node {i}","x":{},"y":0,"w":10,"h":10}}"#,
            i * 12
        ));
    }
    json.push(']');
    nodes(&json)
}

/// The ids of the rows of the app layer, in its order.
pub fn app_ids(rt: &Rt) -> Vec<String> {
    rt.state
        .app
        .state()
        .layers
        .iter()
        .map(|r| r.id.clone())
        .collect()
}

/// The ids of the rows in the tree, top to bottom.
pub fn shown_ids(rt: &Rt) -> Vec<String> {
    row_keys(rt)
        .into_iter()
        .map(|k| k.strip_prefix("layer-").expect("a row key").to_owned())
        .collect()
}

/// The wheel over the list, in points, down for positive.
pub fn scroll_by(rt: &mut Rt, dy: f32) {
    rt.wheel(130.0, 300.0, -dy);
    settle(rt);
}

/// Tab (or Shift+Tab) and one frame, as a held key gives: the key of the element that has the focus then.
pub fn tab(rt: &mut Rt, shift: bool) -> String {
    rt.key(rune::edit::KeyEvent {
        key: rune::edit::Key::Tab,
        mods: rune::edit::Mods {
            shift,
            ..Default::default()
        },
    });
    rt.frame(1.0 / 60.0);
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
        .expect("a focus")
}
