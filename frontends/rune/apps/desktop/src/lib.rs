//! The shell of the native desktop app (E8.2.2). It owns what a front end owns: one [`App`], the network half that carries
//! out the app's effects (`meldframe-net`), and the cached shape of the canvas. It holds no editor rule (U2): a click, a
//! button and the state it shows are the app layer's, sent as actions and read back from `AppState`.
//!
//! The server is reached by [`State::connect`] (or [`State::from_environment`]: the address, file, actor and token come from
//! the environment and the git-ignored `.dev-token`, never from an argument). The network thread loads the file and Rune's
//! `setup` and `poll` hooks hand its answers to the app layer as actions, so the window opens at once on an empty file and
//! the status says what is going on. A state made with [`State::with_nodes`] has no network: the app's effects wait in
//! [`State::outbox`], which the headless tests read.
//!
//! The same shell builds for the browser (`apps/web-rune`, E8.4.1): the network half (`meldframe-net`, blocking sockets and
//! threads) is native only, so for `wasm32` it is left out. A state made with [`State::standalone`] has the scene it was given
//! and the notice that it has no server (the scene page); one made with `State::connect_web` (`link_web.rs`, E8.4.2) starts the
//! browser half, `meldframe-net-web`, over `fetch` and the browser's WebSocket. The view, the state and the tree dump are the
//! same code.
//!
//! What is not done: no window was opened on macOS, the token is not in the system keychain, and a file that diverged from the
//! server's events halts the app and is not loaded again.

pub mod editor;
#[cfg(not(target_arch = "wasm32"))]
pub mod headless;
mod incoming;
pub mod keys;
#[cfg(not(target_arch = "wasm32"))]
mod link;
#[cfg(target_arch = "wasm32")]
mod link_web;
mod overlay;
pub mod tree;

pub use incoming::Incoming;
#[cfg(target_arch = "wasm32")]
pub use link_web::{post, selected_nodes};

use canvas_ui_rune::SceneShape;
use meldframe_app::{Action, App, Connection, Direction, Effect, LoadError};
#[cfg(not(target_arch = "wasm32"))]
use meldframe_net::{Config, ConfigError, Net as NativeNet, Problem};
#[cfg(target_arch = "wasm32")]
use meldframe_net_web::{Problem, WebNet as Net};
use meldframe_protocol::Node;
use meldframe_ui_rune::bound::{self, Colour, space};
use meldframe_ui_rune::controls::mount;
use meldframe_ui_rune::{BAR_HEIGHT, THEME, button, colour, status_line};
use rune::{AppSpec, Cx, El, col, row};

/// The size the window opens at, in points.
pub const WINDOW_SIZE: (f32, f32) = (900.0, 640.0);

/// The actor of a state with no server: only the tests have one.
const ACTOR: &str = "user:desktop";

/// What is wrong with reaching the server, as the status line words it. The words are fixed: no text of the server is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// No usable address, token or file name in the environment.
    #[cfg(not(target_arch = "wasm32"))]
    Config(ConfigError),
    /// The network half could not load the file or open the socket (the words are the two halves').
    Net(Problem),
    /// The build has no way to reach a server: the browser build of E8.4.1 reads a file served beside the page.
    Standalone,
}

impl Notice {
    pub fn words(&self) -> String {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Notice::Config(e) => e.to_string(),
            Notice::Net(Problem::Refused { status }) => {
                format!("the server did not accept the token ({status})")
            }
            Notice::Net(Problem::Server { status: 0 }) => "the server did not answer".into(),
            Notice::Net(Problem::Server { status }) => format!("the server answered {status}"),
            Notice::Standalone => "this build has no server connection".into(),
        }
    }
}

/// The state of the window: the app layer, the network half or what it has been asked to do, and the cached shape of the canvas.
#[derive(Debug)]
pub struct State {
    app: App,
    /// The effects of the app when there is no network half.
    outbox: Vec<Effect>,
    /// What to connect to, until `setup` starts the network half (it is given the waker there).
    #[cfg(not(target_arch = "wasm32"))]
    config: Option<Config>,
    #[cfg(target_arch = "wasm32")]
    web_config: Option<meldframe_net_web::WebConfig>,
    #[cfg(not(target_arch = "wasm32"))]
    net: Option<NativeNet>,
    #[cfg(target_arch = "wasm32")]
    net: Option<Net>,
    notice: Option<Notice>,
    /// What the last pasted or dropped file came to, when it was refused (`Incoming::Notice`); gone when the next one is taken.
    intake: Option<String>,
    shape: SceneShape,
    /// Whether the platform is a Mac: how a key is written for the person, and which modifier the primary one is (`keys`).
    mac: bool,
    /// The view state of the command palette (`overlay`).
    palette: overlay::PaletteView,
    /// The name of the file the state was asked to open (the host's own setting, not text from the server), for the editor's
    /// header; none for a state that was handed its nodes.
    file: Option<String>,
    /// The actor this state edits as: its own changes carry no label in the Layers panel.
    actor: String,
}

impl State {
    /// An app on a file and the connection it would have after the socket opens. `connected` stands for the socket having
    /// opened: this slice has none, so only a test sets it.
    pub fn with_nodes(nodes: Vec<Node>, connected: bool) -> State {
        let app = App::new(ACTOR, "desktop", 1, nodes, 0).expect("the nodes load");
        let mut state = State::of(app);
        if connected {
            state.act(Action::Connected { now_ms: 0 });
        }
        state
    }

    fn of(app: App) -> State {
        State {
            app,
            outbox: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            config: None,
            #[cfg(target_arch = "wasm32")]
            web_config: None,
            net: None,
            notice: None,
            intake: None,
            shape: SceneShape::default(),
            mac: cfg!(target_os = "macos"),
            palette: overlay::PaletteView::default(),
            file: None,
            actor: ACTOR.to_owned(),
        }
    }

    /// A file with the nodes it is given and no way to reach a server, which the status line says; the error is the app layer's
    /// words for nodes it refuses to load. The browser build starts from this: the nodes are a scene file served beside the page.
    pub fn standalone(nodes: Vec<Node>) -> Result<State, LoadError> {
        let app = App::new(ACTOR, "web", 1, nodes, 0)?;
        Ok(State {
            notice: Some(Notice::Standalone),
            ..State::of(app)
        })
    }

    /// An empty file and no connection, and no way to make one.
    pub fn offline() -> State {
        State::with_nodes(Vec::new(), false)
    }

    /// Send an action to the app layer and hand its effects to the network half, or keep them when there is none. True when
    /// the app raised an event, which is how it says something the view shows has changed (a tick or a heartbeat raises none).
    ///
    /// The events themselves are dropped: this shell draws from the state and would otherwise keep them all. So an
    /// `Event::Refused` (a refused op or request) and an `Event::Diverged` are not shown as such; the connection state shows
    /// the second one as Halted, and nothing offers to load the file again yet.
    pub fn apply(&mut self, action: Action) -> bool {
        let before = self.app.state().overlay;
        let effects = self.app.dispatch(action);
        !self.settle(effects, before).is_empty()
    }

    /// Hand the effects of the app to the half of this target; a state with none keeps them in its outbox.
    fn route(&mut self, effects: Vec<Effect>) {
        #[cfg(target_arch = "wasm32")]
        if let Some(net) = &mut self.net {
            net.sync(effects, &self.app.state().connection);
        } else {
            self.outbox.extend(effects);
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.carry(effects);
    }

    /// [`State::apply`] for a caller that does not ask whether the view changed.
    pub fn act(&mut self, action: Action) {
        self.apply(action);
    }

    /// Whether the platform is a Mac.
    pub fn mac(&self) -> bool {
        self.mac
    }

    /// Say which platform the keys are for (a test of the other one).
    pub fn set_mac(&mut self, mac: bool) {
        self.mac = mac;
    }

    /// Whether the element with this key is a field that takes text: it owns every key (`KeyFocus::TextField`). The shell has none of its
    /// own: the palette's search field is under an open overlay, so it counts as a region of that card and Control or Command and K
    /// still reaches the app layer from it (`keys::focus`).
    pub(crate) fn is_field(&self, _key: &str) -> bool {
        false
    }

    /// What is wrong with reaching the server, if anything.
    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    /// Whether the canvas draws laid-out boxes (the host flag `layout_on_canvas` of the app layer).
    pub fn set_layout_on_canvas(&mut self, on: bool) {
        self.app.set_layout_on_canvas(on);
    }

    /// The app layer, for reading.
    pub fn app(&self) -> &App {
        &self.app
    }

    /// The effects the app asked the transport for, not carried out yet.
    pub fn outbox(&self) -> &[Effect] {
        &self.outbox
    }

    /// The words of the status line: the connection, and what is wrong with reaching the server or with the last file taken.
    pub fn status_words(&self) -> String {
        status_words(self)
    }

    /// The cached shape of the canvas, for its counters.
    pub fn shape(&self) -> &SceneShape {
        &self.shape
    }

    /// The actor this state edits as.
    pub fn actor(&self) -> &str {
        &self.actor
    }

    /// The name of the file this state opens, when it was made to open one.
    pub fn file(&self) -> Option<&str> {
        self.file.as_deref()
    }
}

/// The words of a connection state, for the status line.
fn connection_words(connection: &Connection) -> String {
    match connection {
        Connection::Connecting => "Connecting".into(),
        Connection::Live => "Connected".into(),
        Connection::Reconnecting { attempt } => format!("Reconnecting, attempt {attempt}"),
        Connection::Offline => "Offline".into(),
        Connection::Halted => "Stopped, reload the file".into(),
    }
}

/// The status line: the connection state, and what is wrong with reaching the server when something is.
fn status_words(state: &State) -> String {
    let connection = connection_words(&state.app.state().connection);
    let words: Vec<String> = state
        .notice
        .iter()
        .map(Notice::words)
        .chain(state.intake.clone())
        .collect();
    if words.is_empty() {
        connection
    } else {
        format!("{connection}: {}", words.join(" "))
    }
}

/// The window: a bar with Move, Undo and the connection state over the canvas, and the card of the overlay that is open (the command
/// palette or the shortcut sheet) over both.
pub fn view(state: &State, cx: &mut Cx<State>) -> El {
    let shown = state.app.state();
    // What the app layer takes: a halted connection drops every change, and the app layer says whether the very press the
    // button sends (a coarse nudge to the right) would move something and be accepted.
    let live = shown.connection != Connection::Halted;
    let can_move = live && state.app.can_nudge(Direction::Right, true);
    let bar = row()
        .key("bar")
        .h(BAR_HEIGHT)
        .w_full()
        .center_y()
        .gap(space::S2)
        .px(space::S3)
        .fill(colour(Colour::Surface))
        .child(button("move", "Move", can_move, |s: &mut State| {
            // The step is the app layer's rule (`Action::Nudge`): the coarse one, 10 units, to the right.
            s.act(Action::Nudge {
                direction: Direction::Right,
                coarse: true,
            });
        }))
        .child(button(
            "undo",
            "Undo",
            live && shown.history.can_undo,
            |s: &mut State| s.act(Action::Undo {}),
        ))
        .child(status_line("status", status_words(state)));
    let canvas = canvas_ui_rune::view(&state.app, &state.shape, |s: &mut State, actions| {
        for action in actions {
            s.act(action);
        }
    });
    let page = col().w_full().h_full().child(bar).child(canvas);
    // The page is always rooted, with an overlay open or not: Rune hands the focus back by the path of what had it.
    let k = bound::shared_kit(THEME);
    let mut layer = Vec::new();
    overlay::build(state, &k, &mut layer);
    mount(cx, &k, page, layer)
}

/// The app spec of the window, made from how its state is built. Rune's `setup` starts the network half with its waker, and
/// `poll` (run on every frame and on every wake) hands what the network brought to the app layer. The hooks run on every
/// host (the web runtime calls them like a window does), so one spec covers the desktop and the browser.
pub fn spec(init: fn() -> State) -> AppSpec<State> {
    spec_with(init, view)
}

/// [`spec`] for another root view: the hooks are the same, so the root is the one thing that differs (`editor::Root`).
pub(crate) fn spec_with(
    init: fn() -> State,
    root: fn(&State, &mut Cx<State>) -> El,
) -> AppSpec<State> {
    let spec = AppSpec {
        on_key: Some(keys::on_key),
        ..AppSpec::new("Meldframe", WINDOW_SIZE, init, root)
    };
    #[cfg(target_arch = "wasm32")]
    let spec = AppSpec {
        setup: Some(|state: &mut State, wake: rune::Waker| state.start_web(wake)),
        poll: Some(|state: &mut State, _: f64, _: &mut rune::Tx| state.drain_web()),
        ..spec
    };
    #[cfg(not(target_arch = "wasm32"))]
    let spec = AppSpec {
        setup: Some(|state: &mut State, wake: meldframe_net::Waker| state.start(wake)),
        poll: Some(|state: &mut State, _: f64, _: &mut rune::Tx| state.drain()),
        ..spec
    };
    spec
}
