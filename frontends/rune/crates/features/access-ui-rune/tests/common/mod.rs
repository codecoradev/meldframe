//! The rig of the access screens tests: the bar and the two screens over the real app layer (`App`), with the kit's page mount and no
//! window system. A press goes to the app as the action it is, the events of the dispatch go to the view state, and the effects the app
//! asks of a transport are kept as data. What the server says is handed to the app as the raw answers the shell hands over
//! (`Wire::Access`), written as the JSON `meldframe-http-grants` and `meldframe-http-approvals` send.
#![allow(dead_code)]

pub mod data;
pub mod states;

use access_ui_rune::{PanelUi, Props, agents_dialog, approvals_dialog, bar};
use meldframe_app::{AccessAnswer, AccessOp, AccessRequest, Action, App, Effect, Wire};
use meldframe_ui_rune::bound::{self, Theme};
use meldframe_ui_rune::controls::mount;
use rune::{Cx, El, ElementInfo, Env, Runtime, col};

pub use data::*;

pub struct Live {
    pub theme: Theme,
    pub app: App,
    pub ui: PanelUi,
    /// The effects the app asked of a transport.
    pub effects: Vec<Effect>,
    /// The requests among them, in order.
    pub requests: Vec<AccessRequest>,
}

pub type Rt = Runtime<Live>;

fn view(s: &Live, cx: &mut Cx<Live>) -> El {
    let k = bound::shared_kit(s.theme);
    let mut layer = Vec::new();
    let props = Props {
        theme: s.theme,
        access: &s.app.state().access,
        ui: &s.ui,
        utc_offset_min: 0,
    };
    let mut page = col().key("page").w_full().h_full().gap(8.0);
    if let Some(bar) = bar(props, send) {
        page = page.child(bar);
    }
    agents_dialog(props, send, &mut layer);
    approvals_dialog(props, send, &mut layer);
    mount(cx, &k, page, layer)
}

fn send(s: &mut Live, out: access_ui_rune::Out) {
    s.ui.sent(&out);
    s.dispatch(out.action());
}

impl Live {
    /// Send an action to the app, keep its effects, and tell the view state what it raised.
    pub fn dispatch(&mut self, action: Action) {
        let fx = self.app.dispatch(action);
        for e in &fx {
            if let Effect::Access { request } = e {
                self.requests.push(request.clone());
            }
        }
        self.effects.extend(fx);
        let events = self.app.take_events();
        if self.app.state().access.agents.open || self.app.state().access.approvals.open {
            self.ui.saw(&events);
        } else {
            self.ui.closed();
        }
    }
}

/// A live app (connected, empty file) behind the bar and the screens, in a window of 1000 by 800.
pub fn window(theme: Theme) -> Rt {
    rune::text::set_system_fonts(false);
    let mut app = App::new("person:ada", "test", 1, Vec::new(), 0).expect("an empty file loads");
    app.dispatch(Action::Connected { now_ms: 0 });
    let live = Live {
        theme,
        app,
        ui: PanelUi::default(),
        effects: Vec::new(),
        requests: Vec::new(),
    };
    let mut rt = Runtime::new(
        live,
        view,
        (1000.0, 800.0),
        Env::new(theme == Theme::Dark, 1.0),
    );
    settle(&mut rt);
    rt
}

/// What the server says: hand the app a raw answer, as the shell does, and draw.
pub fn answer(rt: &mut Rt, answer: AccessAnswer) {
    tell(
        rt,
        Action::Wire {
            wire: Wire::Access { answer },
        },
    );
}

/// An action of the app (a step of the screens, the clock) and draw.
pub fn tell(rt: &mut Rt, action: Action) {
    rt.update(|s, _| s.dispatch(action));
    settle(rt);
}

pub fn op(rt: &mut Rt, op: AccessOp) {
    tell(rt, Action::Access { op });
}

pub fn settle<S>(rt: &mut Runtime<S>) {
    for _ in 0..4 {
        rt.frame(0.0);
    }
    rt.settle_all();
    rt.frame(0.0);
}

/// Let the entrance of an open dialog and the exit of a closed one finish, as a window's frames do.
pub fn rest<S>(rt: &mut Runtime<S>) {
    for _ in 0..40 {
        rt.frame(1.0 / 60.0);
    }
}

pub fn element<S>(rt: &Runtime<S>, key: &str) -> Option<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
}

#[track_caller]
pub fn rect<S>(rt: &Runtime<S>, key: &str) -> [f32; 4] {
    element(rt, key)
        .unwrap_or_else(|| panic!("no element keyed {key}"))
        .rect
}

/// The text of the element keyed `key`.
pub fn text<S>(rt: &Runtime<S>, key: &str) -> Option<String> {
    element(rt, key).and_then(|e| e.text)
}

/// The text of the label under the element keyed `key`: what a kit button or switch draws.
pub fn words_under<S>(rt: &Runtime<S>, key: &str) -> Vec<String> {
    let Some(parent) = element(rt, key) else {
        return Vec::new();
    };
    rt.elements()
        .into_iter()
        .filter(|e| e.path.starts_with(&parent.path) && e.path != parent.path)
        .filter_map(|e| e.text)
        .collect()
}

pub fn press<S>(rt: &mut Runtime<S>, key: &str) {
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("no element keyed {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

pub fn key<S>(rt: &mut Runtime<S>, key: rune::Key) {
    rt.key(rune::KeyEvent {
        key,
        mods: rune::Mods::default(),
    });
    settle(rt);
}

pub fn focused<S>(rt: &Runtime<S>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

/// Tab until the control keyed `to` has the focus.
#[track_caller]
pub fn tab_to<S>(rt: &mut Runtime<S>, to: &str) {
    for _ in 0..60 {
        key(rt, rune::Key::Tab);
        if focused(rt).as_deref() == Some(to) {
            return;
        }
    }
    panic!("Tab never reached {to}: {:?}", focused(rt));
}

/// The keys of the controls a Tab visits, in order, from the first Tab until it comes round.
pub fn tab_stops<S>(rt: &mut Runtime<S>) -> Vec<String> {
    let mut out = Vec::new();
    for _ in 0..80 {
        key(rt, rune::Key::Tab);
        let Some(k) = focused(rt) else { break };
        if out.contains(&k) {
            break;
        }
        out.push(k);
    }
    out
}

/// The golden `name` of this crate's `tests/golden`: the tree of the window as `meldframe-kit/1` JSON, byte for byte.
/// `MELDFRAME_UPDATE_GOLDEN=1` writes the file instead.
#[track_caller]
pub fn golden<S>(name: &str, rt: &Runtime<S>) {
    let mut text =
        serde_json::to_string_pretty(&meldframe_ui_rune::gallery::dump(rt)).expect("json");
    text.push('\n');
    let file = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.json"));
    if std::env::var_os("MELDFRAME_UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(file.parent().expect("a directory")).expect("the directory");
        std::fs::write(&file, &text).expect("the golden is written");
        return;
    }
    let want = std::fs::read_to_string(&file).unwrap_or_else(|e| {
        panic!(
            "{}: {e}; MELDFRAME_UPDATE_GOLDEN=1 writes it",
            file.display()
        )
    });
    assert!(
        want == text,
        "{name} differs from its golden; MELDFRAME_UPDATE_GOLDEN=1 writes it, and the diff says what changed"
    );
}
