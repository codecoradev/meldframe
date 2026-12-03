//! The rig of the tests that go through the real app layer: the layer over the canvas in a window of the editor's size, with the view
//! state the host holds (`ToastUi`) and a record of what the controls asked for.

use feedback_ui_rune::{
    ErrorPage, Failure, Out, Props, ToastUi, Tone, error_page, layer, page_for,
};
use meldframe_app::{Action, App, Event, Frame};
use meldframe_ui_rune::bound::{self, Theme};
use meldframe_ui_rune::controls::mount;
use rune::{Cx, El, Env, Runtime, el};
use serde_json::json;

/// The window of the smallest layout the editor is checked at.
pub const SIZE: (f32, f32) = (1280.0, 800.0);

/// The actor of the window.
pub const OWN: &str = "person:ada";

pub struct Live {
    pub theme: Theme,
    pub app: App,
    pub toast: ToastUi,
    pub ready: bool,
    pub canvas_error: Option<String>,
    /// What the controls asked for, in order.
    pub sent: Vec<Out>,
    /// The clock of the window, which only the test moves.
    pub now: u64,
    pub events: Vec<Event>,
}

pub type LiveRt = Runtime<Live>;

impl Live {
    /// What a press does, as a host does it: the toast answers its own Dismiss, the rest is recorded.
    fn out(&mut self, out: Out) {
        self.sent.push(out);
        if out == Out::DismissToast {
            self.toast.dismiss();
        }
    }

    /// What the app layer does with an action, and what the toast does with its events (the Activity panel is closed here).
    pub fn act(&mut self, action: Action) {
        self.app.dispatch(action);
        let events = self.app.take_events();
        self.toast.saw(&events, false, self.now);
        self.events.extend(events);
    }
}

fn view(s: &Live, cx: &mut Cx<Live>) -> El {
    let k = bound::shared_kit(s.theme);
    let props = Props {
        theme: s.theme,
        state: s.app.state(),
        nodes: s.app.nodes(),
        ready: s.ready,
        canvas_error: s.canvas_error.as_deref(),
        toast: &s.toast,
    };
    let page = el()
        .w_full()
        .h_full()
        .child(layer(props, |s: &mut Live, out| s.out(out)));
    mount(cx, &k, page, Vec::new())
}

/// A node as the wire writes it.
pub fn node_of(id: &str, kind: &str, parent: Option<&str>) -> meldframe_protocol::Node {
    serde_json::from_value(json!({"id": id, "type": kind, "name": id, "parentId": parent, "x": 0, "y": 0, "w": 100, "h": 80}))
        .expect("a node")
}

/// A file with a frame and a rectangle in it.
pub fn with_frame() -> Vec<meldframe_protocol::Node> {
    vec![
        node_of("f1", "frame", None),
        node_of("r1", "rect", Some("f1")),
    ]
}

/// A file with a loose rectangle and a text and no frame.
pub fn loose() -> Vec<meldframe_protocol::Node> {
    vec![node_of("r1", "rect", None), node_of("t1", "text", None)]
}

/// A connected app over `nodes`.
pub fn app_over(nodes: Vec<meldframe_protocol::Node>) -> App {
    let mut app = App::new(OWN, "test", 1, nodes, 0).expect("the file loads");
    app.dispatch(Action::Connected { now_ms: 0 });
    app.take_events();
    app
}

/// The window over `app`, canvas ready.
pub fn window(theme: Theme, app: App) -> LiveRt {
    rune::text::set_system_fonts(false);
    let live = Live {
        theme,
        app,
        toast: ToastUi::default(),
        ready: true,
        canvas_error: None,
        sent: Vec::new(),
        now: 1_000,
        events: Vec::new(),
    };
    let mut rt = Runtime::new(live, view, SIZE, Env::new(theme == Theme::Dark, 1.0));
    super::settle(&mut rt);
    rt
}

/// The window over a connected app that holds `nodes`.
pub fn live(theme: Theme, nodes: Vec<meldframe_protocol::Node>) -> LiveRt {
    window(theme, app_over(nodes))
}

/// Change the host's state (the app, the toast, the flags) and draw again.
pub fn update(rt: &mut LiveRt, f: impl FnOnce(&mut Live)) {
    rt.update(|s, _| f(s));
    super::settle(rt);
}

/// Tell the app layer an action and draw what it says.
pub fn tell(rt: &mut LiveRt, action: Action) {
    update(rt, |s| s.act(action));
}

/// `n` changes made while the connection was down, so that they wait for the server.
pub fn edits(app: &mut App, n: usize) {
    for i in 0..n {
        app.dispatch(Action::Move {
            id: "r1".into(),
            x: 10.0 + i as f64,
            y: 5.0,
        });
    }
    app.take_events();
}

/// The connection dropped: offline, with `pending` changes that wait.
pub fn offline(nodes: Vec<meldframe_protocol::Node>, pending: usize) -> App {
    let mut app = app_over(nodes);
    app.dispatch(Action::Disconnected {});
    edits(&mut app, pending);
    app
}

/// The connection dropped and the first attempt to restore it is under way.
pub fn reconnecting(nodes: Vec<meldframe_protocol::Node>, pending: usize) -> App {
    let mut app = offline(nodes, pending);
    app.dispatch(Action::Reconnect { now_ms: 5_000 });
    app.take_events();
    app
}

/// The file and the server's events no longer fit: an event of this actor's own key that says something else.
pub fn diverged(nodes: Vec<meldframe_protocol::Node>) -> App {
    let mut app = app_over(nodes);
    let fx = app.dispatch(Action::Move {
        id: "r1".into(),
        x: 10.0,
        y: 5.0,
    });
    let ops = fx.iter().find_map(|e| match e {
        meldframe_app::Effect::SendOps { ops } => Some(ops.clone()),
        _ => None,
    });
    let key = ops.and_then(|o| o.first().map(|o| o.key.clone()));
    app.dispatch(Action::Frame {
        now_ms: 1,
        frame: Frame::Event {
            seq: 1,
            actor: OWN.into(),
            key,
            command: meldframe_protocol::Command::RemoveNode { id: "r1".into() },
        },
    });
    app.take_events();
    app
}

/// The server turned the client away: the raw answer of a refused load, handed over as a shell does.
pub fn refused(nodes: Vec<meldframe_protocol::Node>, code: &str, message: &str) -> App {
    let mut app = app_over(nodes);
    let body = json!({"error": {"code": code, "message": message, "retryable": false}}).to_string();
    app.dispatch(Action::Wire {
        wire: meldframe_app_model::Wire::ConnectRefused {
            now_ms: 5,
            status: 403,
            body,
        },
    });
    app.take_events();
    app
}

fn toasted(theme: Theme, words: &str, tone: Tone) -> LiveRt {
    let mut rt = live(theme, with_frame());
    update(&mut rt, |s| s.toast.show(words, tone, s.now));
    rt
}

fn with_error(theme: Theme, app: meldframe_app::App, detail: &str) -> LiveRt {
    let mut rt = window(theme, app);
    update(&mut rt, |s| s.canvas_error = Some(detail.to_owned()));
    rt
}

/// The layer in each state the web copy has.
pub fn layer_states(theme: Theme) -> Vec<(String, LiveRt)> {
    let name = |n: &str| format!("{n}.{}", theme.name());
    vec![
        (
            name("banner-reconnecting"),
            window(theme, reconnecting(with_frame(), 0)),
        ),
        (
            name("banner-reconnecting-pending"),
            window(theme, reconnecting(with_frame(), 2)),
        ),
        (
            name("banner-offline"),
            window(theme, offline(with_frame(), 1)),
        ),
        (name("banner-halted"), window(theme, diverged(with_frame()))),
        (
            name("banner-refused-kind"),
            window(
                theme,
                refused(
                    with_frame(),
                    "client_kind_refused",
                    "this server does not accept desktop clients; it accepts: web, agent",
                ),
            ),
        ),
        (
            name("banner-refused-old"),
            window(theme, refused(with_frame(), "client_too_old", "")),
        ),
        (
            name("banner-canvas-error"),
            with_error(theme, app_over(with_frame()), "no GPU adapter was found"),
        ),
        (
            name("banners-both"),
            with_error(theme, offline(with_frame(), 1), ""),
        ),
        (
            name("toast-warning"),
            toasted(theme, "That node no longer exists.", Tone::Warning),
        ),
        (
            name("toast-danger"),
            toasted(
                theme,
                "This delete needs the owner's approval and was not done.",
                Tone::Danger,
            ),
        ),
        (name("nothing-to-say"), live(theme, with_frame())),
    ]
}

/// Move a rectangle, which the app sends as one op, and the key of that op.
pub fn sent_key(rt: &mut LiveRt) -> String {
    let fx = rt.state.app.dispatch(Action::Move {
        id: "r1".into(),
        x: 3.0,
        y: 0.0,
    });
    fx.iter()
        .find_map(|e| match e {
            meldframe_app::Effect::SendOps { ops } => Some(ops[0].key.clone()),
            _ => None,
        })
        .expect("sent")
}

/// The error page alone, in a window of the editor's size.
pub struct Page {
    pub theme: Theme,
    pub page: ErrorPage,
    pub sent: Vec<Out>,
}

pub type PageRt = Runtime<Page>;

fn page_view(s: &Page, cx: &mut Cx<Page>) -> El {
    let k = bound::shared_kit(s.theme);
    mount(
        cx,
        &k,
        error_page(s.theme, &s.page, |s: &mut Page, out| s.sent.push(out)),
        Vec::new(),
    )
}

pub fn error_window(theme: Theme, page: ErrorPage) -> PageRt {
    rune::text::set_system_fonts(false);
    let state = Page {
        theme,
        page,
        sent: Vec::new(),
    };
    let mut rt = Runtime::new(state, page_view, SIZE, Env::new(theme == Theme::Dark, 1.0));
    super::settle(&mut rt);
    rt
}

/// The empty state of a file with no frame, and the layer of a canvas that is not ready.
pub fn empty_states(theme: Theme) -> Vec<(String, LiveRt)> {
    let name = |n: &str| format!("empty-{n}.{}", theme.name());
    let mut not_ready = live(theme, loose());
    update(&mut not_ready, |s| s.ready = false);
    vec![
        (name("no-frame"), live(theme, loose())),
        (name("halted"), window(theme, diverged(loose()))),
        (name("not-ready"), not_ready),
    ]
}

/// The error page for each kind of failure.
pub fn page_states(theme: Theme) -> Vec<(String, PageRt)> {
    let name = |n: &str| format!("error-{n}.{}", theme.name());
    let load = |status: u16, body: &str| Failure::Load {
        status,
        body: body.into(),
    };
    vec![
        (
            name("no-access"),
            error_window(
                theme,
                page_for(&load(403, "{\"error\":{\"code\":\"forbidden\"}}"), false),
            ),
        ),
        (
            name("not-accepted-dev"),
            error_window(theme, page_for(&load(401, "unauthenticated"), true)),
        ),
        (
            name("unreachable"),
            error_window(theme, page_for(&load(0, ""), false)),
        ),
        (
            name("server"),
            error_window(theme, page_for(&load(503, "try later"), false)),
        ),
        (
            name("start"),
            error_window(
                theme,
                page_for(
                    &Failure::Start {
                        message: "no GPU adapter was found".into(),
                    },
                    false,
                ),
            ),
        ),
    ]
}
