//! The state of the window: the app layer, the network half or what it has been asked to do, the notice about reaching the server and the cached shape of the canvas.

use canvas_images_rune::ImageHost;
use canvas_ui_rune::SceneShape;
use editor_layout_rune::MenuId;
use feedback_ui_rune::ToastUi;
use layers_ui_rune::Follow;
use meldframe_app::{Action, App, CameraOp, Connection, Effect, Event, LoadError};
#[cfg(not(target_arch = "wasm32"))]
use meldframe_net::{Config, ConfigError, Net as NativeNet, Problem};
#[cfg(target_arch = "wasm32")]
use meldframe_net_web::{Problem, WebNet as Net};
use meldframe_protocol::Node;
use meldframe_ui_rune::bound::Theme;
use text_edit_ui_rune::TextUi;

use crate::{overlay, panels};

/// The actor of a state with no server: only the tests have one.
pub(crate) const ACTOR: &str = "user:desktop";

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
    pub(crate) app: App,
    /// The effects of the app when there is no network half.
    pub(crate) outbox: Vec<Effect>,
    /// What to connect to, until `setup` starts the network half (it is given the waker there).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) config: Option<Config>,
    #[cfg(target_arch = "wasm32")]
    pub(crate) web_config: Option<meldframe_net_web::WebConfig>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) net: Option<NativeNet>,
    #[cfg(target_arch = "wasm32")]
    pub(crate) net: Option<Net>,
    pub(crate) notice: Option<Notice>,
    /// What the last pasted or dropped file came to, when it was refused (`Incoming::Notice`); gone when the next one is taken.
    pub(crate) intake: Option<String>,
    pub(crate) shape: SceneShape,
    /// The host half of the images of the file: it asks for the bytes of the assets the scene names, decodes them within its limits and
    /// settles them for the painter (`images`). It starts again with the file.
    pub(crate) images: ImageHost,
    /// Whether the platform is a Mac: how a key is written for the person, and which modifier the primary one is (`keys`).
    pub(crate) mac: bool,
    /// The view state of the command palette (`overlay`).
    pub(crate) palette: overlay::PaletteView,
    /// The name of the file the state was asked to open (the host's own setting, not text from the server), for the editor's
    /// header; none for a state that was handed its nodes.
    pub(crate) file: Option<String>,
    /// The actor this state edits as: its own changes carry no label in the Layers panel.
    pub(crate) actor: String,
    /// The draft of the text being edited (the field's own state: keystrokes, caret and composition), which follows
    /// `AppState::text_edit` after every dispatch.
    pub(crate) text: TextUi,
    /// The selection the Layers list has followed: which row it has already been asked to show (`State::follow_layers`).
    pub(crate) layers: Follow,
    /// The view state of the panels (the text of the fields of the Properties and the Variables panels, the lanes of the Activity
    /// panel), which follows the app layer after every dispatch.
    pub(crate) panels: panels::PanelsUi,
    /// The zone the Activity panel writes the time of a batch in, minutes east of UTC: 0 until the host sets it.
    pub(crate) utc_offset_min: i32,
    /// Whether the actions of a burst are being applied (`apply_all`): the panels are synced once when it ends, not after each one.
    pub(crate) batching: bool,
    /// The toast of the feedback layer: the message that is up and when it came (`feedback`).
    pub(crate) toast: ToastUi,
    /// The clock the toast and the Retry button read, in milliseconds on the wall clock the network half stamps with.
    pub(crate) clock: fn() -> u64,
    /// What a restart of the network half needs, kept once it has started (`feedback::reload`); none for a state with no network.
    pub(crate) restart: Option<crate::feedback::Restart>,
    /// Whether the file has been loaded since this app was made: the app layer says nothing of it (`Action::Reload` is the load, so the
    /// shell notes it in `apply`). Until it has, a problem of the network half is a failed load, which the error page says.
    pub(crate) loaded: bool,
    /// The theme the window is drawn in. The app layer has no theme, so it is the shell's own choice, and nothing stores it: a window
    /// made again starts dark.
    pub(crate) theme: Theme,
    /// The menu of the chrome that is open (the File menu, the New frame menu or the zoom menu), if any: menus stay with the component
    /// library, so the app layer does not know them.
    pub(crate) menu: Option<MenuId>,
    /// Whether Space is held down: the pointer machine of the app layer reads `PointerInput::space` on each event (a press while it
    /// is held pans). `keys::on_key` sets it (`State::set_space`), and the pointer actions stamp the flag the shell mirrors into
    /// (`State::space_flag`). A lost key-up is caught by the canvas's leave, which stamps `space: false`.
    pub(crate) space_flag_cell: std::rc::Rc<std::cell::Cell<bool>>,
    /// Whether the error page has been asked for the focus since it came up (`State::focus_error_page`); false while it is not shown, so
    /// it is asked again each time it comes back.
    pub(crate) error_focused: bool,
    /// What the Export section and dialog use of the platform: the file save, the clipboard and whether a PNG can be drawn (`export`).
    pub(crate) export_io: crate::export::ExportIo,
    /// What the host does when a person who was signed in is signed out (`access`).
    pub(crate) signed_out: crate::access::SignedOut,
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

    pub(crate) fn of(app: App) -> State {
        // "Auto layout on canvas" starts on, as the web page's does (`/?canvaslayout=` and the palette switch it). Nothing stores the
        // choice, so a window made again starts on whatever it was left at.
        let mut app = app;
        app.set_layout_on_canvas(true);
        let images = ImageHost::new();
        State {
            shape: SceneShape::with_assets(images.assets()),
            images,
            app,
            outbox: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            config: None,
            #[cfg(target_arch = "wasm32")]
            web_config: None,
            net: None,
            notice: None,
            intake: None,
            mac: cfg!(target_os = "macos"),
            palette: overlay::PaletteView::default(),
            file: None,
            actor: ACTOR.to_owned(),
            text: TextUi::default(),
            layers: Follow::default(),
            panels: panels::PanelsUi::default(),
            utc_offset_min: 0,
            batching: false,
            toast: ToastUi::default(),
            clock: crate::feedback::wall_ms,
            restart: None,
            loaded: false,
            theme: Theme::Dark,
            menu: None,
            space_flag_cell: std::rc::Rc::new(std::cell::Cell::new(false)),
            error_focused: false,
            export_io: crate::export::ExportIo::default(),
            signed_out: crate::access::SignedOut::default(),
        }
    }

    /// Make this state the one of the fresh app `app`, keeping what belongs to the person and the host and not to the file: the
    /// platform, the zone, the name of the file and the actor, the toast, the clock and what a restart needs. The panels, the drafts,
    /// the cached shape and the notice start again, because they were made for the file that was dropped.
    pub(crate) fn renew(&mut self, app: App) {
        // The canvas is laid out once and tells the app its size then; it is the same element after the new app, so it would not say
        // so again, and a fresh app that does not know the size cannot centre a frame or fit the view.
        let viewport = self.app.state().viewport;
        let layout = self.app.layout_on_canvas();
        // The images of the file that was dropped go with it; the window's waker is the host's, so the new host keeps it.
        let wake = self.images.waker();
        let kept = State {
            theme: self.theme,
            mac: self.mac,
            utc_offset_min: self.utc_offset_min,
            file: self.file.take(),
            actor: std::mem::take(&mut self.actor),
            toast: std::mem::take(&mut self.toast),
            clock: self.clock,
            restart: self.restart.take(),
            export_io: self.export_io.clone(),
            signed_out: self.signed_out.hook(),
            ..State::of(app)
        };
        *self = kept;
        if let Some(wake) = wake {
            self.images.set_waker(wake);
        }
        self.app.set_layout_on_canvas(layout);
        self.apply(Action::Camera {
            op: CameraOp::SetViewport {
                w: viewport.w,
                h: viewport.h,
            },
        });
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
        let reload = matches!(action, Action::Reload { .. });
        let before = self.app.state().overlay;
        let effects = self.app.dispatch(action);
        let events = self.settle(effects, before);
        // The file is loaded when the app took the load: a reload it refused (nodes it cannot hold) leaves it as it was.
        self.loaded |= reload && !events.iter().any(|e| matches!(e, Event::Refused { .. }));
        !events.is_empty()
    }

    /// [`State::apply`] for each of `actions` in order, with the fields of the panels brought in step once, after the last (what a burst
    /// of events from the server comes to: nothing draws between two of them, and the Properties sync builds the panel again). True when
    /// the app raised an event for any of them.
    pub fn apply_all(&mut self, actions: Vec<Action>) -> bool {
        if actions.is_empty() {
            return false;
        }
        self.batching = true;
        let mut changed = false;
        for action in actions {
            changed |= self.apply(action);
        }
        self.batching = false;
        self.panels.sync(self.app.state());
        changed
    }

    /// How many times the Properties panel and the Variables panel were really synced with the app layer (a test hook: the Properties
    /// sync is skipped while what it reads is unchanged).
    #[doc(hidden)]
    pub fn panel_syncs(&self) -> (usize, usize) {
        self.panels.runs()
    }

    /// Hand the effects of the app to the half of this target; a state with none keeps them in its outbox.
    pub(crate) fn route(&mut self, effects: Vec<Effect>) {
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

    /// Say which zone the times of the Activity panel are written in, in minutes east of UTC. Nothing reads the system's zone yet, so
    /// a window shows UTC until a host calls this.
    pub fn set_utc_offset_min(&mut self, minutes: i32) {
        self.utc_offset_min = minutes;
    }

    /// The Space flag the pointer actions stamp (`PointerInput::space`): the shell writes it from its key handler
    /// ([`State::set_space`]) and the canvas's pointer closures read it each event, so a press while Space is held pans.
    pub(crate) fn space_flag(&self) -> canvas_ui_rune::Space {
        canvas_ui_rune::Space::of(std::rc::Rc::clone(&self.space_flag_cell))
    }

    /// Set whether Space is held: the shell's key handler calls this from [`keys::on_key`] and [`keys::on_key_up`]. The key itself
    /// goes on to the app layer (which answers nothing for a bare Space and keeps it from repeating), and the canvas reads the flag.
    pub fn set_space(&mut self, held: bool) {
        self.space_flag_cell.set(held);
    }

    /// Whether Space is held (the shell's own view of the flag, for the tests).
    pub fn space(&self) -> bool {
        self.space_flag_cell.get()
    }

    /// Ask the Layers list to show the row of a node selected somewhere else: it draws the rows in view only, and the toolkit scrolls to a
    /// row by its key either way. The window calls it from `poll`, which runs after every handler and before the view commits. True never.
    pub(crate) fn follow_layers(&mut self, tx: &mut rune::Tx) -> bool {
        self.layers.reveal(&self.app.state().selection, tx);
        false
    }

    /// Ask the field of the Import variables dialog to take the focus when the dialog has just opened, however it was opened. The window
    /// calls it from `poll`, as it does [`State::follow_layers`]. True never.
    pub(crate) fn focus_dialogs(&mut self, tx: &mut rune::Tx) -> bool {
        self.panels.focus_import(tx);
        false
    }

    /// The theme the window is drawn in: dark until [`State::toggle_theme`] or [`State::set_theme`] says otherwise.
    pub fn theme(&self) -> Theme {
        self.theme
    }

    /// Draw the window in `theme`. The choice is the shell's and nothing stores it (no platform adapter keeps a setting yet), so a
    /// window made again starts dark.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    /// Switch between the dark and the light theme: the Light theme button of the corner.
    pub fn toggle_theme(&mut self) {
        self.theme = match self.theme {
            Theme::Dark => Theme::Light,
            Theme::Light => Theme::Dark,
        };
    }

    /// The menu of the chrome that is open, if any.
    pub fn menu(&self) -> Option<MenuId> {
        self.menu
    }

    /// Whether the platform is a Mac.
    pub fn mac(&self) -> bool {
        self.mac
    }

    /// Say which platform the keys are for (a test of the other one).
    pub fn set_mac(&mut self, mac: bool) {
        self.mac = mac;
    }

    /// Whether the element with this key is a field that takes text: it owns every key (`KeyFocus::TextField`). The editor of an open
    /// text edit is the shell's one field so far. When the palette opens over an edit, the editor's field loses the focus and its blur
    /// sends the draft as a commit, which ends the edit, so a palette field keyed alike (`input`) is not read as the editor's from the
    /// next dispatch on (`tests/text_field.rs`); the app layer itself does not end an edit when an overlay opens.
    pub(crate) fn is_field(&self, key: &str) -> bool {
        self.text.owns_key(key)
    }

    /// What is wrong with reaching the server, if anything.
    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    /// Whether the canvas draws laid-out boxes (the host flag `layout_on_canvas` of the app layer).
    pub fn set_layout_on_canvas(&mut self, on: bool) {
        self.app.set_layout_on_canvas(on);
        // The flag decides what the Properties panel says of a node's place, so its fields follow it.
        self.panels.sync(self.app.state());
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
pub(crate) fn connection_words(connection: &Connection) -> String {
    match connection {
        Connection::Connecting => "Connecting".into(),
        Connection::Live => "Connected".into(),
        Connection::Reconnecting { attempt } => format!("Reconnecting, attempt {attempt}"),
        Connection::Offline => "Offline".into(),
        Connection::Halted => "Stopped, reload the file".into(),
    }
}

/// The status line: the connection state, and what is wrong with reaching the server when something is.
pub(crate) fn status_words(state: &State) -> String {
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
