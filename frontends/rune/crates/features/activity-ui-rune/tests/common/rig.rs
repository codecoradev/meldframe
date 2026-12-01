//! The rig of the Activity panel tests: the panel in a window of its own over data the tests build as the app layer would give it
//! (`fixtures`), with the kit's page mount, no window system, and a log of what each press sent. The data are fixtures and the host is a few lines; what the app layer does with
//! an action is its own tests'.
use super::fixtures::Data;
use activity_ui_rune::{Out, PanelUi, Props, panel};
use meldframe_app_model::{
    Action, ActivityOp, ActivityState, Checkpoint, CheckpointsStatus, Confirm,
};
use meldframe_ui_rune::bound::{self, Theme};
use meldframe_ui_rune::controls::mount;
use rune::{Cx, El, ElementInfo, Env, Runtime, col};

/// The actor of the window: its lane is called You.
pub const OWN: &str = "person:ada";

pub struct Shown {
    pub theme: Theme,
    pub activity: ActivityState,
    pub checkpoints: Vec<Checkpoint>,
    pub can_create: bool,
    pub status: CheckpointsStatus,
    pub confirm: Option<Confirm>,
    pub ui: PanelUi,
    /// What the controls sent, as `Debug` text.
    pub sent: Vec<String>,
}

pub type Rt = Runtime<Shown>;

fn view(s: &Shown, cx: &mut Cx<Shown>) -> El {
    let k = bound::shared_kit(s.theme);
    let mut layer = Vec::new();
    let page = col().w_full().child(panel(
        Props {
            theme: s.theme,
            activity: &s.activity,
            checkpoints: &s.checkpoints,
            can_create: s.can_create,
            status: s.status,
            own: OWN,
            confirm: s.confirm.as_ref(),
            ui: &s.ui,
            utc_offset_min: 0,
        },
        |s: &mut Shown, out| {
            s.sent.push(format!("{out:?}"));
            // The host tells the view state what was sent, as `Live` does.
            if let Out::Action(a) = &out {
                s.ui.sent(a);
            }
            match &out {
                Out::Lane { actor, open } => s.ui.set_lane(actor, *open),
                // What `meldframe-app` does with the questions (its `confirm.rs` tests hold the rules): ask opens, an answer closes.
                Out::Action(Action::Activity { op }) => match op {
                    ActivityOp::AskRevert { batch } => s.confirm = Some(Confirm::revert(batch)),
                    ActivityOp::AskRestore { id } => {
                        s.confirm = Some(Confirm::Restore { id: id.clone() })
                    }
                    ActivityOp::Cancel {}
                    | ActivityOp::ConfirmRevert { .. }
                    | ActivityOp::ConfirmRestore { .. } => s.confirm = None,
                    ActivityOp::SetTab { .. } => {}
                },
                Out::Action(_) => {}
            }
        },
        &mut layer,
    ));
    mount(cx, &k, page, layer)
}

/// The panel at the width of the right card's Activity tab (360) over `data`, in a window tall enough for all of it.
pub fn window(theme: Theme, data: Data) -> Rt {
    rune::text::set_system_fonts(false);
    let shown = Shown {
        theme,
        activity: data.activity,
        checkpoints: data.checkpoints,
        can_create: data.can_create,
        status: data.status,
        confirm: None,
        ui: PanelUi::default(),
        sent: Vec::new(),
    };
    let mut rt = Runtime::new(
        shown,
        view,
        (360.0, 1600.0),
        Env::new(theme == Theme::Dark, 1.0),
    );
    settle(&mut rt);
    rt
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

/// Change the data the way the app layer would, then draw.
pub fn update(rt: &mut Rt, f: impl FnOnce(&mut Shown)) {
    rt.update(|s, _| f(s));
    settle(rt);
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
    for _ in 0..40 {
        key(rt, rune::Key::Tab);
        if focused(rt).as_deref() == Some(to) {
            return;
        }
    }
    panic!("Tab never reached {to}: {:?}", focused(rt));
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

/// Every text, label and description of the window and of its accessibility tree, to ask whether a character is anywhere in them.
pub fn all_text<S>(rt: &Runtime<S>) -> Vec<String> {
    let mut out = Vec::new();
    for e in rt.elements() {
        out.extend([e.text, e.label, e.description].into_iter().flatten());
    }
    out.push(rt.accessibility_json().to_string());
    out
}
