//! The rig of the tests that go through the real app layer: the panel over an `App` that is given what the server would say (pages of
//! batch headers, the list of checkpoints), with the kit's page mount and no window system. A press goes to the app as the action it is,
//! the events of the dispatch go to the panel's status line, and the effects the app asks of a transport are kept.

use super::rig::OWN;
use activity_ui_rune::{Out, PanelUi, Props, panel};
use meldframe_app::App;
use meldframe_app::Frame;
use meldframe_app_model::{Action, BatchHeader, BatchPage, CheckpointRow, ReviewState};
use meldframe_ui_rune::bound::{self, Theme};
use meldframe_ui_rune::controls::mount;
use rune::{Cx, El, Env, Runtime, col};

pub struct Live {
    pub theme: Theme,
    pub app: App,
    pub ui: PanelUi,
    /// The effects the app asked of a transport, as `Debug` text.
    pub effects: Vec<String>,
}

pub type LiveRt = Runtime<Live>;

fn view(s: &Live, cx: &mut Cx<Live>) -> El {
    let k = bound::shared_kit(s.theme);
    let st = s.app.state();
    let mut layer = Vec::new();
    let page = col().w_full().child(panel(
        Props {
            theme: s.theme,
            activity: &st.activity,
            checkpoints: &st.checkpoints,
            can_create: st.can_create_checkpoint,
            status: st.checkpoints_status,
            own: OWN,
            confirm: st.confirm.as_ref(),
            ui: &s.ui,
            utc_offset_min: 0,
        },
        |s: &mut Live, out| match out {
            Out::Lane { actor, open } => s.ui.set_lane(&actor, open),
            Out::Action(a) => {
                s.ui.sent(&a);
                let fx = s.app.dispatch(a);
                s.effects.extend(fx.iter().map(|e| format!("{e:?}")));
                let events = s.app.take_events();
                s.ui.saw(&events);
            }
        },
        &mut layer,
    ));
    mount(cx, &k, page, layer)
}

/// A live app (connected, empty) behind the panel at the width of the Activity tab.
pub fn live(theme: Theme) -> LiveRt {
    rune::text::set_system_fonts(false);
    let mut app = App::new(OWN, "test", 1, Vec::new(), 0).expect("an empty file loads");
    app.dispatch(Action::Connected { now_ms: 0 });
    let live = Live {
        theme,
        app,
        ui: PanelUi::default(),
        effects: Vec::new(),
    };
    let mut rt = Runtime::new(
        live,
        view,
        (360.0, 1800.0),
        Env::new(theme == Theme::Dark, 1.0),
    );
    super::rig::settle(&mut rt);
    rt
}

/// What the server says: send an action to the app and draw.
pub fn tell(rt: &mut LiveRt, action: Action) {
    rt.update(|s, _| {
        s.app.dispatch(action);
    });
    super::rig::settle(rt);
}

/// A batch header as the server sends it.
pub fn header(n: u32, actor: &str, prefix: &str, note: Option<&str>) -> BatchHeader {
    BatchHeader {
        n,
        rev: u64::from(n),
        actor: actor.into(),
        key_prefix: prefix.into(),
        tool: "apply_commands".into(),
        commands: 4,
        written: 4,
        atomic: false,
        first_seq: 1,
        last_seq: 4,
        at_ms: 1_700_000_000_000,
        note: note.map(str::to_owned),
        review: ReviewState::Unreviewed,
        reviewed_by: None,
        reviewed_at_ms: None,
    }
}

pub fn page(batches: Vec<BatchHeader>, unreviewed: u32, can_review: bool) -> Action {
    Action::BatchesLoaded {
        page: BatchPage {
            batches,
            has_more: false,
            unreviewed_count: unreviewed,
            can_review,
        },
    }
}

pub fn checkpoints(rows: Vec<CheckpointRow>, can_create: bool) -> Action {
    Action::CheckpointsLoaded {
        checkpoints: rows,
        can_create,
    }
}

/// Change the live state the way the host would, then draw.
pub fn update_live(rt: &mut LiveRt, f: impl FnOnce(&mut Live)) {
    rt.update(|s, _| f(s));
    super::rig::settle(rt);
}

/// An op of another actor that the server ordered as number `seq`: it adds a node called `name` (the key says which batch it is in,
/// `<prefix>:<index>`). Written as the JSON of the wire, so what the app layer decodes is what a server would send.
pub fn remote_add(seq: u64, actor: &str, key: &str, id: &str, name: &str) -> Action {
    let frame: Frame = serde_json::from_value(serde_json::json!({
        "type": "event", "seq": seq, "actor": actor, "key": key,
        "command": {"type": "addNode", "node": {"id": id, "type": "frame", "name": name, "parentId": null}},
    }))
    .expect("an event frame");
    Action::Frame {
        now_ms: 1_700_000_000_000,
        frame,
    }
}

/// The header of a batch of that actor arrives (the live frame of the server): the app layer makes the row from it and the ops it holds.
pub fn batch_frame(h: BatchHeader, unreviewed: u32) -> Action {
    Action::Frame {
        now_ms: 1_700_000_000_000,
        frame: Frame::Batch {
            header: h,
            unreviewed_count: unreviewed,
        },
    }
}
