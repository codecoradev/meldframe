//! The rig of the file list page tests: the page and its question over the real app layer (`App`), with the kit's page mount and no window
//! system. A press goes to the app as the action it is, the effects the app asks of a shell are kept as data, and what the server says is
//! handed to the app as the raw answers the shell hands over (`Wire::Files`), written as the JSON `meldframe-http` sends.
#![allow(dead_code)]

pub mod states;

use files_ui_rune::{FilesUi, Out, Props, delete_dialog, files_page};
use meldframe_app::{Action, App, Effect, FilesAnswer, FilesOp, FilesRequest, Wire};
use meldframe_ui_rune::bound::{self, Theme};
use meldframe_ui_rune::controls::mount;
use rune::{Cx, El, ElementInfo, Env, Runtime};
use serde_json::{Value, json};

/// 2023-11-14 22:13:20 UTC, in milliseconds.
pub const T: u64 = 1_700_000_000_000;
pub const MIN: u64 = 60_000;

pub struct Live {
    pub theme: Theme,
    pub app: App,
    pub ui: FilesUi,
    /// Every effect the app asked of a shell.
    pub effects: Vec<Effect>,
    /// The file requests among them, in order.
    pub requests: Vec<FilesRequest>,
}

pub type Rt = Runtime<Live>;

fn view(s: &Live, cx: &mut Cx<Live>) -> El {
    let k = bound::shared_kit(s.theme);
    let mut layer = Vec::new();
    let props = Props {
        theme: s.theme,
        files: &s.app.state().files,
        ui: &s.ui,
        utc_offset_min: 0,
    };
    let page = files_page(props, send, |s: &mut Live| s.ui.edit_mut());
    delete_dialog(props, send, &mut layer);
    mount(cx, &k, page, layer)
}

fn send(s: &mut Live, out: Out) {
    s.dispatch(out.action());
}

impl Live {
    /// Send an action to the app, keep its effects, and bring the draft in step.
    pub fn dispatch(&mut self, action: Action) {
        let fx = self.app.dispatch(action);
        for e in &fx {
            if let Effect::Files { request } = e {
                self.requests.push(request.clone());
            }
        }
        self.effects.extend(fx);
        self.app.take_events();
        self.ui.sync(&self.app.state().files);
    }
}

/// A live app (connected, empty file) behind the page, in a window of 1000 by 800.
pub fn window(theme: Theme) -> Rt {
    rune::text::set_system_fonts(false);
    let mut app = App::new("person:ada", "test", 1, Vec::new(), 0).expect("an empty file loads");
    app.dispatch(Action::Connected { now_ms: 0 });
    let live = Live {
        theme,
        app,
        ui: FilesUi::default(),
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

/// The id of the n-th file of the tests.
pub fn fid(n: u32) -> String {
    format!("f_{n:020}")
}

/// A file as the server lists it.
pub fn file(n: u32, title: Option<&str>, updated: u64) -> Value {
    let mut v = json!({ "id": fid(n), "seq": u64::from(n), "createdAt": updated - 5 * MIN, "updatedAt": updated });
    if let Some(t) = title {
        v["title"] = json!(t);
    }
    v
}

/// A file with an id of its own, for a hostile one.
pub fn file_named(id: &str, title: Option<&str>) -> Value {
    let mut v = file(1, title, T);
    v["id"] = json!(id);
    v
}

/// What the server says to a read of the list.
pub fn page(rt: &mut Rt, after: Option<&str>, files: Vec<Value>, next: Option<&str>) {
    let mut body = json!({ "files": files });
    if let Some(n) = next {
        body["next"] = json!(n);
    }
    answer(
        rt,
        FilesAnswer::Page {
            after: after.map(str::to_owned),
            status: 200,
            body: body.to_string(),
        },
    );
}

/// Open the page and let the server answer the first read with `files`.
pub fn open_with(rt: &mut Rt, files: Vec<Value>) {
    op(rt, FilesOp::Show {});
    page(rt, None, files, None);
}

/// What the server says: hand the app a raw answer, as the shell does, and draw.
pub fn answer(rt: &mut Rt, answer: FilesAnswer) {
    tell(
        rt,
        Action::Wire {
            wire: Wire::Files { answer },
        },
    );
}

/// An action of the app and draw.
pub fn tell(rt: &mut Rt, action: Action) {
    rt.update(|s, _| s.dispatch(action));
    settle(rt);
}

pub fn op(rt: &mut Rt, op: FilesOp) {
    tell(rt, Action::Files { op });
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

/// Every text, label and description of the window.
pub fn all_text<S>(rt: &Runtime<S>) -> Vec<String> {
    rt.elements()
        .into_iter()
        .flat_map(|e| [e.text, e.label, e.description])
        .flatten()
        .collect()
}

/// Whether the control keyed `key` is disabled, as a screen reader is told.
#[track_caller]
pub fn disabled<S>(rt: &Runtime<S>, key: &str) -> bool {
    let tree = rt.accessibility_tree();
    let (_, n) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.author_id() == Some(key))
        .unwrap_or_else(|| panic!("no accessible node keyed {key}"));
    n.is_disabled()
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
