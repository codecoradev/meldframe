//! The rig of the Variables panel tests: the panel in a window of its own over the real app layer, with no window system. Every request the
//! panel makes is kept in `sent` and then given to the app layer, as a shell does, and the panel's state is brought in step with the answer.
// Each test file uses some of these.
#![allow(dead_code)]

use meldframe_app::{Action, App, Event, VariablesPanel};
use meldframe_protocol::{Command, Node};
use meldframe_ui_rune::bound::{Colour, Theme, colour, shared_kit, size, space};
use meldframe_ui_rune::controls;
use rune::{Cx, El, ElementInfo, Env, Key, KeyEvent, Mods, Runtime, col};
use serde_json::{Value, json};
use variables_ui_rune::{Host, Out, PanelUi, View, import_dialog, manage_dialog, variables_panel};

pub mod import;
pub mod states;

pub const OWN: &str = "person:ada";

pub struct Shown {
    pub app: App,
    pub ui: PanelUi,
    pub theme: Theme,
    /// What the panel draws instead of the app layer's own answer (a state the app layer cannot make here).
    pub panel_override: Option<VariablesPanel>,
    /// The dialogs' state and the limits the Import variables dialog draws instead of the app layer's own (two numbers the app layer
    /// takes from one constant, so a test that tells them apart has to make them).
    pub io_override: Option<(
        meldframe_app_model::VariablesIo,
        meldframe_app_model::AppLimits,
    )>,
    /// What the panel asked for, in order.
    pub sent: Vec<Action>,
    /// The events of every dispatch, in order.
    pub events: Vec<Event>,
    /// How many times the person pressed Choose a file in the Import variables dialog.
    pub chose_file: usize,
    /// Whether the host draws no Export variables dialog (`Host::without_export`).
    pub no_export: bool,
    /// The ticket of the latest press on Choose a file: what a host keeps until its chooser answers.
    pub ticket: Option<variables_ui_rune::Ticket>,
}

pub type Rt = Runtime<Shown>;

impl Shown {
    /// What a shell does with a request: keep it, give it to the app layer, and bring the panel's state in step with the answer.
    pub fn dispatch(&mut self, a: Action) {
        self.sent.push(a.clone());
        self.app.dispatch(a);
        self.events.extend(self.app.take_events());
        self.ui.sync(self.app.state());
    }
}

fn view(s: &Shown, cx: &mut Cx<Shown>) -> El {
    let kit = shared_kit(s.theme);
    let host = Host::new(
        |s: &mut Shown| &mut s.ui,
        |s: &mut Shown, out| match out {
            Out::Action(a) => s.dispatch(a),
            Out::ChooseImportFile(t) => {
                s.chose_file += 1;
                s.ticket = Some(t);
            }
        },
    );
    let host = if s.no_export {
        host.without_export()
    } else {
        host
    };
    // The card the panel is in: the colour its fields are drawn against, and its padding.
    let mut layer = Vec::new();
    let view = View {
        panel: s
            .panel_override
            .as_ref()
            .unwrap_or(&s.app.state().variables),
        ..View::of(s.app.state())
    };
    let view = match &s.io_override {
        Some((io, limits)) => View { io, limits, ..view },
        None => view,
    };
    manage_dialog(&kit, &host, &s.ui, view, &mut layer);
    import_dialog(&kit, &host, &s.ui, view, &mut layer);
    let page = col()
        .w_full()
        .fill(colour(s.theme, Colour::Surface))
        .padding(space::S4)
        .child(variables_panel(&kit, &host, &s.ui, view));
    controls::mount(cx, &kit, page, layer)
}

pub fn nodes(json: &str) -> Vec<Node> {
    serde_json::from_str(json).expect("the nodes parse")
}

/// A page with a rectangle, an ellipse and a text on it.
pub const FILE: &str = r##"[
  {"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560},
  {"id": "r1", "type": "rect", "name": "Box", "parentId": "root", "x": 10, "y": 20, "w": 100, "h": 50},
  {"id": "e1", "type": "ellipse", "name": "Dot", "parentId": "root", "x": 10, "y": 90, "w": 40, "h": 40},
  {"id": "t1", "type": "text", "name": "Title", "parentId": "root", "x": 400, "y": 10, "w": 100, "h": 30, "text": "Hi"}
]"##;

/// A colour of the tokens as the six hex digits a variable holds.
pub fn hex(theme: Theme, role: Colour) -> String {
    colour(theme, role).hex()[..7].to_owned()
}

pub fn command(v: Value) -> Command {
    serde_json::from_value(v).expect("a command")
}

/// The commands that make a collection `appearance` of two modes, `light` and `dark`, with the colours `bg`, `ink` (an alias of `bg` in
/// the dark mode) and `accent`, and the numbers `round` and `fade`; and a collection `spacing` of one mode with the number `gap`.
pub fn variables() -> Vec<Command> {
    let var = |id: &str, collection: &str, kind: &str, values: Value| {
        command(
            json!({"type": "addVariable", "variable": {"id": id, "collection": collection, "name": id, "type": kind, "values": values}}),
        )
    };
    vec![
        command(
            json!({"type": "addCollection", "collection": {"id": "c1", "name": "appearance",
            "modes": [{"id": "light", "name": "Light"}, {"id": "dark", "name": "Dark"}]}}),
        ),
        var(
            "bg",
            "c1",
            "color",
            json!({"light": hex(Theme::Light, Colour::Surface), "dark": hex(Theme::Dark, Colour::Surface)}),
        ),
        var(
            "ink",
            "c1",
            "color",
            json!({"light": hex(Theme::Light, Colour::Text), "dark": {"var": "bg"}}),
        ),
        var(
            "accent",
            "c1",
            "color",
            json!({"light": hex(Theme::Light, Colour::Accent), "dark": hex(Theme::Dark, Colour::Accent)}),
        ),
        var("round", "c1", "number", json!({"light": 4, "dark": 12})),
        var("fade", "c1", "number", json!({"light": 1, "dark": 0.5})),
        command(
            json!({"type": "addCollection", "collection": {"id": "c2", "name": "spacing",
            "modes": [{"id": "m1", "name": "default"}]}}),
        ),
        var("gap", "c2", "number", json!({"m1": 8})),
    ]
}

pub fn settle(rt: &mut Rt) {
    for _ in 0..4 {
        rt.frame(0.0);
    }
    rt.settle_all();
    rt.frame(0.0);
}

/// The panel in the inspector's width over `file`, with `commands` applied and `select` selected.
pub fn window_with(file: Vec<Node>, commands: Vec<Command>, select: &[&str], theme: Theme) -> Rt {
    rune::text::set_system_fonts(false);
    let mut app = App::new(OWN, "test", 1, file, 0).expect("the file loads");
    app.dispatch(Action::Connected { now_ms: 0 });
    if !commands.is_empty() {
        app.dispatch(Action::EditVariables { commands });
    }
    app.dispatch(Action::Select {
        ids: select.iter().map(|s| (*s).to_owned()).collect(),
    });
    let mut ui = PanelUi::new();
    ui.sync(app.state());
    let shown = Shown {
        app,
        ui,
        theme,
        panel_override: None,
        io_override: None,
        sent: Vec::new(),
        events: Vec::new(),
        chose_file: 0,
        no_export: false,
        ticket: None,
    };
    let mut rt = Runtime::new(
        shown,
        view,
        (size::INSPECTOR, 1400.0),
        Env::new(theme == Theme::Dark, 1.0),
    );
    settle(&mut rt);
    rt
}

/// The panel over the file of `FILE` and the variables of `variables()`, with nothing selected.
pub fn window(theme: Theme) -> Rt {
    window_with(nodes(FILE), variables(), &[], theme)
}

/// Give the app layer an action as another actor or the host would, then draw.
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

/// The text of the element keyed `key`.
pub fn text(rt: &Rt, key: &str) -> Option<String> {
    element(rt, key).and_then(|e| e.text)
}

/// The input of the field keyed `field`, which is `input` under its root.
#[track_caller]
pub fn input(rt: &Rt, field: &str) -> ElementInfo {
    let root = must(rt, field);
    rt.elements()
        .into_iter()
        .find(|e| {
            e.key.as_deref() == Some("input") && e.path.starts_with(&format!("{}/", root.path))
        })
        .unwrap_or_else(|| panic!("no input in {field}"))
}

/// The text shown in the field keyed `field`.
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

/// Click the element keyed `key`.
pub fn click(rt: &mut Rt, key: &str) {
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("no element keyed {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

/// Tab until the editor of the field keyed `field` has the focus (the list scrolls, so a row below its fold cannot be pressed with the
/// pointer, and the keyboard is how a person gets there).
#[track_caller]
pub fn tab_to_field(rt: &mut Rt, field: &str) {
    let root = must(rt, field).path;
    for _ in 0..60 {
        if focused(rt).is_some_and(|e| e.path.starts_with(&format!("{root}/"))) {
            return;
        }
        press_key(rt, Key::Tab);
    }
    panic!(
        "Tab never reached {field}: {:?}",
        focused(rt).map(|e| e.path)
    );
}

/// Focus the editor of `field` with the keyboard, select all and type `text` over it.
pub fn enter(rt: &mut Rt, field: &str, text: &str) {
    tab_to_field(rt, field);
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

/// What the panel asked for, as the JSON of the actions.
pub fn sent_json(rt: &Rt) -> Vec<Value> {
    rt.state
        .sent
        .iter()
        .map(|a| serde_json::to_value(a).expect("an action is data"))
        .collect()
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

/// Whether the accessibility tree says the control keyed `key` has `state` (`checked`, `pressed`, `disabled`).
pub fn has_state(rt: &Rt, key: &str, state: &str) -> bool {
    a11y(rt, key)["states"]
        .as_array()
        .is_some_and(|s| s.iter().any(|v| v == state))
}

/// The window wide and tall enough for a dialog of the manage view: the panel is 288 wide, and a dialog is centred in the window.
pub fn widen(rt: &mut Rt) {
    rt.set_viewport((960.0, 1100.0), 1.0);
    settle(rt);
}

/// Click the element keyed `key` inside the one keyed `scope` (two controls may have the same key: an option of two switches).
#[track_caller]
pub fn click_under(rt: &mut Rt, scope: &str, key: &str) {
    let root = must(rt, scope).path;
    let e = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && e.path.starts_with(&format!("{root}/")))
        .unwrap_or_else(|| panic!("no element keyed {key} in {scope}"));
    let (x, y) = (e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

/// Select all of the editor of `field` and delete it.
pub fn clear(rt: &mut Rt, field: &str) {
    tab_to_field(rt, field);
    rt.key(KeyEvent {
        key: Key::Command('a'),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    });
    settle(rt);
    press_key(rt, Key::Backspace);
}

/// Every control that takes the focus has a name, a role and a hit area of 24 by 24 points or more (the box of a field, not its editor);
/// how many controls were read. One control is left out, on purpose and said in `tests/manage.rs`: the close button of a kit dialog, which
/// Rune's `Dialog` makes 20 by 20 in its own source.
#[track_caller]
pub fn check_controls(rt: &Rt, name: &str) -> usize {
    let all = rt.elements();
    let mut checked = 0;
    for e in all
        .iter()
        .filter(|e| e.focusable && !e.path.ends_with("-dialog/header/close"))
    {
        let what = format!("{name}: {:?} {}", e.key, e.path);
        assert!(!e.role.is_empty(), "{what}: a role");
        assert!(
            e.label.as_deref().is_some_and(|l| !l.trim().is_empty()),
            "{what}: a name"
        );
        let hit = if e.role == "textbox" {
            all.iter()
                .filter(|b| {
                    b.key.as_deref() == Some("box") && e.path.starts_with(&format!("{}/", b.path))
                })
                .max_by_key(|b| b.path.len())
                .unwrap_or(e)
        } else {
            e
        };
        assert!(
            hit.rect[2] >= size::CONTROL_SM && hit.rect[3] >= size::CONTROL_SM,
            "{what}: {:?}",
            hit.rect
        );
        checked += 1;
    }
    checked
}
