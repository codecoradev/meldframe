//! The rig of the Properties panel tests: the panel in a window of its own over an app layer, with no window system. What is
//! drawn is `AppState::properties`, and every action the panel sends is kept in `sent` and then dispatched, as a shell does.
// Each test file uses some of these.
#![allow(dead_code)]

use meldframe_app::{Action, App, AssetInfo, AssetPage, BindField, Properties, Property};
use meldframe_protocol::Node;
use meldframe_ui_rune::bound::{Colour, Theme, colour, shared_kit};
use meldframe_ui_rune::controls;
use properties_ui_rune::{Host, PanelUi, View, properties_panel};
use rune::{Cx, El, ElementInfo, Env, Key, KeyEvent, Mods, Runtime, col};
use serde_json::{Value, json};

mod dump;
#[allow(dead_code)]
pub mod gridkit;
#[allow(unused_imports)]
pub mod snap;
#[allow(unused_imports)]
pub use dump::golden;

pub const OWN: &str = "person:ada";

pub struct Shown {
    pub app: App,
    pub ui: PanelUi,
    pub theme: Theme,
    /// What the panel draws instead of the app layer's own answer (a state the app layer cannot make here).
    pub props_override: Option<Properties>,
    /// The actions the panel sent, in order.
    pub sent: Vec<Action>,
}

pub type Rt = Runtime<Shown>;

pub fn view(s: &Shown, cx: &mut Cx<Shown>) -> El {
    let kit = shared_kit(s.theme);
    let host = Host::new(
        |s: &mut Shown| &mut s.ui,
        |s: &mut Shown, a: Action| s.dispatch(a),
    );
    let mut layer = Vec::new();
    // The card the panel is in: the colour its hairlines and fields are drawn against.
    let page = col()
        .w_full()
        .fill(colour(s.theme, Colour::Surface))
        .child(properties_panel(
            &kit,
            &host,
            &s.ui,
            View {
                properties: s
                    .props_override
                    .as_ref()
                    .or(s.app.state().properties.as_ref()),
                selected: s.app.state().selection.len(),
                picker: s.app.state().picker.as_ref(),
                assets: &s.app.state().assets,
            },
            &mut layer,
        ));
    controls::mount(cx, &kit, page, layer)
}

impl Shown {
    /// What a shell does with an action: keep it, give it to the app layer and bring the panel in step with the answer.
    pub fn dispatch(&mut self, a: Action) {
        self.sent.push(a.clone());
        self.app.dispatch(a);
        self.ui.sync(&View::of(self.app.state()));
    }
}

pub fn nodes(json: &str) -> Vec<Node> {
    serde_json::from_str(json).expect("the nodes parse")
}

/// The panel 288 points wide (the inspector's width) over `file`, with `select` selected.
pub fn window(file: Vec<Node>, select: &[&str], theme: Theme) -> Rt {
    window_with(file, select, theme, false)
}

pub fn window_laid(file: Vec<Node>, select: &[&str], theme: Theme) -> Rt {
    window_with(file, select, theme, true)
}

/// The panel over `file` with a collection of two modes holding the colour `bg` and the numbers `round` and `fade`, and the fields
/// the `binds` list (node, field, variable) bound to them: the chip of a bound field.
pub fn window_bound(
    file: Vec<Node>,
    select: &[&str],
    theme: Theme,
    binds: &[(&str, BindField, &str)],
) -> Rt {
    let mut rt = window(file, select, theme);
    let command = |v: Value| serde_json::from_value(v).expect("a command");
    let add = |id: &str, kind: &str, a: Value, b: Value| {
        command(
            json!({"type": "addVariable", "variable": {"id": id, "collection": "t", "name": id, "type": kind,
        "values": {"light": a, "dark": b}}}),
        )
    };
    let mut actions = vec![Action::EditVariables {
        commands: vec![
            command(
                json!({"type": "addCollection", "collection": {"id": "t", "name": "appearance",
            "modes": [{"id": "light", "name": "light"}, {"id": "dark", "name": "dark"}]}}),
            ),
            add(
                "bg",
                "color",
                json!(colour(Theme::Light, Colour::Surface).hex()),
                json!(colour(Theme::Dark, Colour::Surface).hex()),
            ),
            add("round", "number", json!(4), json!(12)),
            add("fade", "number", json!(1), json!(0.5)),
        ],
    }];
    for (id, field, variable) in binds {
        actions.push(Action::BindProperty {
            id: (*id).into(),
            field: *field,
            variable: Some((*variable).into()),
        });
    }
    for a in actions {
        act(&mut rt, a);
    }
    rt.state.sent.clear();
    rt
}

fn window_with(file: Vec<Node>, select: &[&str], theme: Theme, laid: bool) -> Rt {
    rune::text::set_system_fonts(false);
    let mut app = App::new(OWN, "test", 1, file, 0).expect("the file loads");
    app.dispatch(Action::Connected { now_ms: 0 });
    app.set_layout_on_canvas(laid);
    app.dispatch(Action::Select {
        ids: select.iter().map(|s| (*s).to_owned()).collect(),
    });
    let mut ui = PanelUi::new();
    ui.sync(&View::of(app.state()));
    let shown = Shown {
        app,
        ui,
        theme,
        props_override: None,
        sent: Vec::new(),
    };
    let mut rt = Runtime::new(
        shown,
        view,
        (288.0, 2600.0),
        Env::new(theme == Theme::Dark, 1.0),
    );
    settle(&mut rt);
    rt
}

pub fn settle(rt: &mut Rt) {
    for _ in 0..4 {
        rt.frame(0.0);
    }
    rt.settle_all();
    rt.frame(0.0);
}

pub fn act(rt: &mut Rt, action: Action) {
    rt.update(|s, _| s.dispatch(action));
    settle(rt);
}

pub fn element(rt: &Rt, key: &str) -> Option<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
}

#[track_caller]
pub fn must(rt: &Rt, key: &str) -> ElementInfo {
    element(rt, key).unwrap_or_else(|| panic!("no element keyed {key}"))
}

/// The element named `name` with `role` inside the element keyed `within`: the input of a field is `input` under its root.
#[track_caller]
pub fn input(rt: &Rt, field: &str) -> ElementInfo {
    let root = must(rt, &format!("prop-{field}"));
    rt.elements()
        .into_iter()
        .find(|e| {
            e.key.as_deref() == Some("input") && e.path.starts_with(&format!("{}/", root.path))
        })
        .unwrap_or_else(|| panic!("no input in {field}"))
}

/// The text shown in the field (the editor's text).
pub fn shown(rt: &Rt, field: &str) -> String {
    input(rt, field).text.unwrap_or_default()
}

pub fn focused(rt: &Rt) -> Option<ElementInfo> {
    rt.elements().into_iter().find(|e| e.focused)
}

pub fn press_key(rt: &mut Rt, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    settle(rt);
}

pub fn type_text(rt: &mut Rt, text: &str) {
    press_key(rt, Key::Text(text.into()));
}

/// Click the field (focus goes to its editor) and replace what it holds by `text`.
pub fn click(rt: &mut Rt, key: &str) {
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("no element keyed {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

/// Focus the editor of `field` with the pointer, select all and type `text` over it.
pub fn enter(rt: &mut Rt, field: &str, text: &str) {
    let root = must(rt, &format!("prop-{field}"));
    let editor = input(rt, field);
    let _ = root;
    let (x, y) = (editor.rect[0] + 2.0, editor.rect[1] + editor.rect[3] / 2.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
    rt.key(KeyEvent {
        key: Key::Command('a'),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    });
    settle(rt);
    type_text(rt, text);
}

/// The typed actions among the ones the panel sent.
pub fn sent_json(rt: &Rt) -> Vec<Value> {
    rt.state
        .sent
        .iter()
        .map(|a| serde_json::to_value(a).expect("an action is data"))
        .collect()
}

/// A page with a plain rectangle, a row frame with mixed padding, a flow child, a text and a frame with a uniform padding.
pub const FILE: &str = r##"[
  {"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560},
  {"id": "r1", "type": "rect", "name": "Box", "parentId": "root", "x": 10.5, "y": 20, "w": 100, "h": 50.255},
  {"id": "r2", "type": "rect", "name": "Twin", "parentId": "root", "x": 10.5, "y": 20, "w": 100, "h": 50.255},
  {"id": "row", "type": "frame", "name": "Row", "parentId": "root", "x": 0, "y": 100, "w": 300, "h": 120,
   "layout": "row", "gap": 8, "padding": 4, "padT": 12, "align": "center", "justify": "between"},
  {"id": "even", "type": "frame", "name": "Even", "parentId": "root", "x": 320, "y": 100, "w": 200, "h": 120,
   "layout": "column", "gap": 6, "padding": 10},
  {"id": "kid", "type": "rect", "name": "Kid", "parentId": "row", "w": 40, "h": 40, "marT": 6, "sw": "hug"},
  {"id": "t1", "type": "text", "name": "Title", "parentId": "root", "x": 400, "y": 10, "w": 100, "h": 30, "text": "Hi"}
]"##;

/// A page with grid frames: one with three columns (fixed, fill with a share, hug) and a row, an auto child and a placed one, a grid that
/// has no tracks written, a grid whose `justify` is `between`, a grid that hugs with a fill child over a hug track, and a column frame whose
/// child still holds a cell.
pub const GRID_FILE: &str = r##"[
  {"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560},
  {"id": "cards", "type": "frame", "name": "Cards", "parentId": "root", "x": 0, "y": 100, "w": 400, "h": 300,
   "layout": "grid", "gap": 8, "padding": 4, "align": "center",
   "columns": [{"kind": "fixed", "size": 100}, {"kind": "fill", "size": 3}, {"kind": "hug"}],
   "rows": [{"kind": "fixed", "size": 40}]},
  {"id": "kid", "type": "rect", "name": "Card", "parentId": "cards", "w": 30, "h": 20},
  {"id": "placed", "type": "rect", "name": "Wide", "parentId": "cards", "w": 30, "h": 20,
   "cell": {"col": 2, "row": 1, "colSpan": 2}},
  {"id": "bare", "type": "frame", "name": "Bare", "parentId": "root", "x": 420, "y": 100, "w": 200, "h": 100, "layout": "grid"},
  {"id": "between", "type": "frame", "name": "Between", "parentId": "root", "x": 420, "y": 220, "w": 200, "h": 100,
   "layout": "grid", "justify": "between", "columns": [{"kind": "fill"}, {"kind": "fill"}]},
  {"id": "hugger", "type": "frame", "name": "Hugger", "parentId": "root", "x": 420, "y": 340, "w": 100, "h": 100,
   "layout": "grid", "sw": "hug", "sh": "hug", "columns": [{"kind": "fill"}, {"kind": "hug"}]},
  {"id": "stretch", "type": "rect", "name": "Stretch", "parentId": "hugger", "w": 30, "h": 20, "sw": "fill"},
  {"id": "flow", "type": "frame", "name": "Flow", "parentId": "root", "x": 640, "y": 100, "w": 120, "h": 100, "layout": "column"},
  {"id": "stray", "type": "rect", "name": "Stray", "parentId": "flow", "w": 30, "h": 20, "cell": {"col": 1, "row": 1}}
]"##;

/// The panel over `select` after each of `props` was set on it (a fill type, a stop added): states the file cannot say without a literal.
pub fn window_set(select: &str, theme: Theme, props: Vec<Property>) -> Rt {
    let mut rt = window(nodes(FILE), &[select], theme);
    for property in props {
        act(
            &mut rt,
            Action::SetProperty {
                id: select.into(),
                property,
            },
        );
    }
    rt.state.sent.clear();
    rt
}

/// The panel over a rectangle with `n` drop shadows (each the soft one the Add button makes).
pub fn window_shadowed(n: usize, theme: Theme) -> Rt {
    let mut rt = window(nodes(FILE), &["r1"], theme);
    for _ in 0..n {
        act(
            &mut rt,
            Action::SetProperty {
                id: "r1".into(),
                property: Property::AddShadow {},
            },
        );
    }
    rt.state.sent.clear();
    rt
}

/// The id of the asset `i`: 64 lowercase hex characters, the first 8 of which tell it apart.
pub fn asset_id(i: usize) -> String {
    format!("{i:08x}{}", "ab".repeat(28))
}

/// The assets the picker lists, asset `i` of the three types the server serves, with sizes from bytes to megabytes.
pub fn assets(from: usize, count: usize) -> Vec<AssetInfo> {
    const MIMES: [&str; 3] = ["image/png", "image/jpeg", "image/webp"];
    const BYTES: [u64; 4] = [500, 2048, 3 * 1024 * 1024, 90_000];
    (from..from + count)
        .map(|i| AssetInfo {
            id: asset_id(i),
            bytes: BYTES[i % BYTES.len()],
            mime: MIMES[i % MIMES.len()].into(),
        })
        .collect()
}

/// The image picker opened for `r1` with its first page of `count` assets read (and a cursor to a next page when `next`).
pub fn window_images(theme: Theme, count: usize, next: bool) -> Rt {
    let mut rt = window(nodes(FILE), &["r1"], theme);
    act(&mut rt, Action::OpenAssets { id: "r1".into() });
    let request = rt.state.app.state().assets.request;
    let page = AssetPage {
        next: next.then(|| asset_id(count - 1)),
        assets: assets(0, count),
    };
    act(
        &mut rt,
        Action::AssetsLoaded {
            request,
            after: None,
            page,
        },
    );
    rt.state.sent.clear();
    rt
}

/// The panel over `file` with a text styled (bold, centred) or a rectangle given a border of the accent colour: the states the file's
/// own fields cannot say without a literal.
pub fn window_styled(select: &str, theme: Theme) -> Rt {
    let mut rt = window(nodes(FILE), &[select], theme);
    let accent = colour(Theme::Dark, Colour::Accent).hex();
    let set = |property| Action::SetProperty {
        id: select.into(),
        property,
    };
    let actions = if select == "t1" {
        vec![
            set(Property::FontWeight(700)),
            set(Property::TextAlign(meldframe_protocol::TextAlign::Center)),
        ]
    } else {
        vec![
            set(Property::BorderWidth(2.0)),
            set(Property::BorderColor(accent)),
            set(Property::BorderPosition(
                meldframe_protocol::BorderPosition::Center,
            )),
        ]
    };
    for a in actions {
        act(&mut rt, a);
    }
    rt.state.sent.clear();
    rt
}

/// The panel is given the answer the app layer gives when another actor removed the variable of every bound field: the core refuses to
/// remove a bound variable and a file with a binding to none does not load, so `App` cannot make `missing` here.
pub fn variables_removed(rt: &mut Rt) {
    rt.update(|s, _| {
        let mut p = s.app.state().properties.clone().expect("a selected node");
        for b in &mut p.bindings {
            b.missing = true;
        }
        s.props_override = Some(p);
    });
    settle(rt);
}

/// The node of the accessibility tree keyed `key`.
#[track_caller]
pub fn a11y(rt: &Rt, key: &str) -> Value {
    fn find(n: &Value, key: &str) -> Option<Value> {
        if n["key"] == key {
            return Some(n.clone());
        }
        n["children"].as_array()?.iter().find_map(|c| find(c, key))
    }
    find(&rt.accessibility_json(), key)
        .unwrap_or_else(|| panic!("no accessibility node keyed {key}"))
}

/// Whether the accessibility tree says the control keyed `key` is checked (a radio that is chosen).
pub fn checked(rt: &Rt, key: &str) -> bool {
    a11y(rt, key)["states"]
        .as_array()
        .is_some_and(|s| s.iter().any(|v| v == "checked"))
}
