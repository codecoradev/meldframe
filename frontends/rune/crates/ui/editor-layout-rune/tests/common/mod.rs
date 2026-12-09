//! The rig of the layout tests: a window with the layout over an app layer and stub parts, with no window system. The parts are
//! plain keyed elements, so what is measured is the layout's own.

// Each test file uses some of these.
#![allow(dead_code)]

use editor_layout_rune::{Hooks, Info, MenuId, Parts, editor};
use meldframe_app::{Action, App, KeyFocus, KeyInput, Modifiers, RightTab};
use meldframe_ui_rune::bound::{Theme, shared_kit};
use meldframe_ui_rune::controls::{Badge, mount};
use rune::{Cx, El, ElementInfo, Env, Runtime, el};

/// The runtime of the rig.
pub type Rt = Runtime<Shown>;

pub struct Shown {
    pub app: App,
    /// Presses the stub canvas received: a press that reaches the canvas through the chrome.
    pub canvas_presses: u32,
    /// The name of the file the header shows.
    pub file: String,
    /// The theme the rig draws in: the host's, which the layout's theme switch asks to change.
    pub theme: Theme,
    /// The open menu: the host's too.
    pub menu: Option<MenuId>,
}

/// What the rig answers the layout: it keeps the open menu and the theme, and a menu row runs the app layer's entry with its id, as the
/// shell's palette does (a new frame is centred on the origin here: the rig has no canvas size).
const HOOKS: Hooks<Shown> = Hooks {
    set_menu: |s, menu| s.menu = menu,
    run: |s, id| {
        s.app.run_palette(id, (0.0, 0.0));
    },
    toggle_theme: |s| {
        s.theme = if s.theme == Theme::Dark {
            Theme::Light
        } else {
            Theme::Dark
        }
    },
};

fn view(s: &Shown, cx: &mut Cx<Shown>) -> El {
    let entries = s.app.palette("", false);
    let mut layer = Vec::new();
    let page = editor(
        s.app.state(),
        Info {
            theme: s.theme,
            file_name: &s.file,
            connection: "Connected",
            activity_badge: Badge::Unknown,
            activity_badge_label: "batches to review",
            entries: &entries,
            menu: s.menu,
        },
        Parts {
            canvas: el()
                .key("canvas")
                .grow(1.0)
                .w_full()
                .on_press(|s: &mut Shown| s.canvas_presses += 1),
            layers: el().key("layers-panel"),
            design: el().key("design-panel"),
            activity: el().key("activity-panel"),
            access: None,
        },
        HOOKS,
        &mut layer,
        |s: &mut Shown, a| {
            s.app.dispatch(a);
        },
    );
    mount(cx, &shared_kit(s.theme), page, layer)
}

/// A window of `size` over an app with no nodes whose connection is live and whose undo and redo have nothing to do.
pub fn window(size: (f32, f32)) -> Runtime<Shown> {
    window_named(size, "Page")
}

/// [`window`] over a file called `file`.
pub fn window_named(size: (f32, f32), file: &str) -> Runtime<Shown> {
    rune::text::set_system_fonts(false);
    let mut app = App::new("user:test", "test", 1, Vec::new(), 0).expect("an empty file loads");
    app.dispatch(Action::Connected { now_ms: 0 });
    let mut rt = Runtime::new(
        Shown {
            app,
            canvas_presses: 0,
            file: file.to_owned(),
            theme: Theme::Dark,
            menu: None,
        },
        view,
        size,
        Env::new(true, 1.0),
    );
    settle(&mut rt);
    rt
}

pub fn settle(rt: &mut Runtime<Shown>) {
    for _ in 0..4 {
        rt.frame(0.0);
    }
}

/// Send an action to the app layer the way a press does, then draw.
pub fn act(rt: &mut Runtime<Shown>, action: Action) {
    rt.update(|s, _| {
        s.app.dispatch(action);
    });
    settle(rt);
}

pub fn tab(rt: &mut Runtime<Shown>, tab: RightTab) {
    act(
        rt,
        Action::Activity {
            op: meldframe_app::ActivityOp::SetTab { tab },
        },
    );
}

/// Option and a digit, as the host reports the physical key (`Digit1` toggles the Layers card, `Digit2` the right card).
pub fn option_digit(rt: &mut Runtime<Shown>, digit: &str) {
    act(
        rt,
        Action::Key {
            input: KeyInput {
                key: digit.to_owned(),
                code: format!("Digit{digit}"),
                modifiers: Modifiers {
                    alt: true,
                    ..Modifiers::default()
                },
                repeat: false,
                composing: false,
                focus: KeyFocus::Page,
            },
        },
    );
}

pub fn element(rt: &Runtime<Shown>, key: &str) -> Option<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
}

/// The rectangle `[x, y, w, h]` of the element keyed `key`; the test fails when there is none.
#[track_caller]
pub fn rect(rt: &Runtime<Shown>, key: &str) -> [f32; 4] {
    element(rt, key)
        .unwrap_or_else(|| panic!("no element keyed {key}"))
        .rect
}

pub fn press(rt: &mut Runtime<Shown>, key: &str) {
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("no element keyed {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

pub const SIZES: [(f32, f32); 2] = [(1440.0, 900.0), (1280.0, 800.0)];

/// Whether the control keyed `key` is pressed in, as the accessibility tree says (`aria-pressed`): none when it has no such state.
pub fn toggled(rt: &Runtime<Shown>, key: &str) -> Option<bool> {
    let tree = rt.accessibility_tree();
    let (_, node) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.author_id() == Some(key))?;
    node.toggled().map(|t| t == rune::accesskit::Toggled::True)
}

/// The text of the element keyed `key`.
pub fn text(rt: &Runtime<Shown>, key: &str) -> Option<String> {
    element(rt, key).and_then(|e| e.text)
}

/// A key press and a frame.
pub fn key(rt: &mut Runtime<Shown>, key: rune::edit::Key) {
    rt.key(rune::edit::KeyEvent {
        key,
        mods: rune::edit::Mods::default(),
    });
    settle(rt);
}

/// Tab until the control keyed `key` has the focus, as a person does.
#[track_caller]
pub fn tab_to(rt: &mut Runtime<Shown>, to: &str) {
    for _ in 0..20 {
        key(rt, rune::edit::Key::Tab);
        if rt
            .elements()
            .iter()
            .any(|e| e.focused && e.key.as_deref() == Some(to))
        {
            return;
        }
    }
    panic!("Tab never reached {to}");
}
