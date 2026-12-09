//! The rig of the tests that go through the real app layer: the section and the dialog over an `App` that holds a file, with the kit's
//! page mount, no window system, the view state the host holds (`ExportUi`) and the platform services as adapters the tests choose. A
//! press goes through `ExportUi::handle` as a host does, and what it hands the app layer is dispatched to it; the effects the app asks
//! of a shell are kept.

use export_ui_rune::{DialogProps, ExportUi, Io, Out, Props, dialog, section};
use meldframe_app::{Action, App, Effect, Event, Frame};
use meldframe_io_core::{
    Clipboard, FileSave, IoError, MemoryClipboard, MemorySave, NullClipboard, NullFileSave, Saved,
};
use meldframe_ui_rune::bound::{self, Theme};
use meldframe_ui_rune::controls::{IconButton, Menu, MenuItem, mount};
use rune::{Cx, El, Env, Runtime, col, row};
use serde_json::{Value, json};

/// The actor of the window.
pub const OWN: &str = "person:ada";

/// What the platform services of a window are.
pub enum Adapters {
    /// A clipboard and a file dialog that keep what they were asked and answer as told.
    Memory {
        clipboard: MemoryClipboard,
        files: MemorySave,
    },
    /// The null adapters.
    Null,
}

pub struct Live {
    pub theme: Theme,
    pub app: App,
    pub ui: ExportUi,
    pub adapters: Adapters,
    /// Whether the window has the menu that has a row for the dialog, and whether it is open.
    pub with_menu: bool,
    pub menu_open: bool,
    /// What the controls sent, as `Debug` text (an action as itself).
    pub sent: Vec<String>,
    /// The effects the app asked of the shell, in order.
    pub effects: Vec<Effect>,
    pub events: Vec<Event>,
    pub seq: u64,
    /// The export state the window draws instead of the app layer's, for a state the app layer does not make (a dialog with no file
    /// and no error). The requests still go to the app layer.
    pub drawn: Option<meldframe_app_model::ExportState>,
    /// The words the PNG controls say instead of the plan, for a platform that cannot draw one.
    pub png_unavailable: Option<&'static str>,
}

pub type LiveRt = Runtime<Live>;

/// The platform services of a window: the adapters the test chose.
fn io(adapters: &Adapters) -> Io<'_> {
    match adapters {
        Adapters::Memory { clipboard, files } => Io { files, clipboard },
        Adapters::Null => Io {
            files: &NullFileSave as &dyn FileSave,
            clipboard: &NullClipboard as &dyn Clipboard,
        },
    }
}

impl Live {
    fn dispatch(&mut self, action: Action) {
        let fx = self.app.dispatch(action);
        self.effects.extend(fx);
        self.events.extend(self.app.take_events());
    }

    /// What a press does, as a host does it.
    pub fn out(&mut self, out: Out) {
        self.sent.push(match &out {
            Out::Action(a) => format!("{a:?}"),
            other => format!("{other:?}"),
        });
        let dialog = self.app.state().export.dialog.clone();
        let io = io(&self.adapters);
        let actions = self.ui.handle(out, dialog.as_ref(), io);
        for a in actions {
            self.dispatch(a);
        }
        self.ui.sync(self.app.state().export.dialog.as_ref());
    }
}

fn view(s: &Live, cx: &mut Cx<Live>) -> El {
    let k = bound::shared_kit(s.theme);
    let st = s.app.state();
    let send = |s: &mut Live, out: Out| s.out(out);
    let mut layer = Vec::new();
    // The menu of the editor that has a row for the dialog, to open it from: the focus goes back to its button.
    let trigger = IconButton::new("file-menu-button", "File menu", k.glyph.chevron_down)
        .on_press(|s: &mut Live| s.menu_open = !s.menu_open)
        .build(&k);
    let menu = Menu::new("file", "File menu", trigger)
        .item(
            MenuItem::new("export", "Export…").on_select(|s: &mut Live| {
                s.menu_open = false;
                s.out(Out::Action(Action::OpenExport {}));
            }),
        )
        .open(s.menu_open)
        .on_close(|s: &mut Live| s.menu_open = false)
        .build(&k, &mut layer);
    let mut page = col().w_full();
    if s.with_menu {
        page = page.child(row().child(menu));
    }
    let export = s.drawn.as_ref().unwrap_or(&st.export);
    let props = Props {
        theme: s.theme,
        export,
        limits: &st.limits,
        png_unavailable: s.png_unavailable,
    };
    if let Some(section) = section(props, send) {
        page = page.child(section);
    }
    dialog(
        DialogProps {
            theme: s.theme,
            export,
            limits: &st.limits,
            png_unavailable: s.png_unavailable,
            unreviewed: st.activity.unreviewed_count,
            ui: &s.ui,
        },
        send,
        &mut layer,
    );
    mount(cx, &k, page, layer)
}

/// A node of the file as the wire writes it.
pub fn node_of(v: Value) -> meldframe_protocol::Node {
    serde_json::from_value(v).expect("a node")
}

/// A frame with a size, the way a file holds one.
pub fn frame(id: &str, name: &str, w: f64, h: f64) -> meldframe_protocol::Node {
    node_of(
        json!({"id": id, "type": "frame", "name": name, "parentId": null, "x": 0, "y": 0, "w": w, "h": h}),
    )
}

pub fn card(id: &str, parent: &str) -> meldframe_protocol::Node {
    node_of(
        json!({"id": id, "type": "rect", "name": "Card", "parentId": parent, "x": 20, "y": 20, "w": 100, "h": 60}),
    )
}

pub fn text_node(id: &str, parent: &str, name: &str) -> meldframe_protocol::Node {
    node_of(
        json!({"id": id, "type": "text", "name": name, "parentId": parent, "x": 20, "y": 20, "text": "Design\twith your agent", "border": {"width": 2}}),
    )
}

/// A connected app over `nodes`, behind the section and the dialog in a window the size of the editor's right card and a bit more.
fn window(
    theme: Theme,
    nodes: Vec<meldframe_protocol::Node>,
    adapters: Adapters,
    (size, with_menu): ((f32, f32), bool),
) -> LiveRt {
    rune::text::set_system_fonts(false);
    let mut app = App::new(OWN, "test", 1, nodes, 0).expect("the file loads");
    app.dispatch(Action::Connected { now_ms: 0 });
    let live = Live {
        theme,
        app,
        ui: ExportUi::default(),
        adapters,
        with_menu,
        menu_open: false,
        sent: Vec::new(),
        effects: Vec::new(),
        events: Vec::new(),
        seq: 0,
        drawn: None,
        png_unavailable: None,
    };
    let mut rt = Runtime::new(live, view, size, Env::new(theme == Theme::Dark, 1.0));
    super::rig::settle(&mut rt);
    rt
}

pub fn memory(answer_copy: Result<(), IoError>, answer_save: Result<Saved, IoError>) -> Adapters {
    Adapters::Memory {
        clipboard: MemoryClipboard::answering(answer_copy),
        files: MemorySave::answering(answer_save),
    }
}

/// A connected app behind the section alone, at the width of the editor's right card (360), with a clipboard and a file dialog that work.
pub fn live(theme: Theme, nodes: Vec<meldframe_protocol::Node>) -> LiveRt {
    window(
        theme,
        nodes,
        memory(Ok(()), Ok(Saved::Done)),
        ((360.0, 600.0), false),
    )
}

/// A connected app behind the section and the dialog, in a window the size of the editor's smallest (1280 by 800) is not needed: the
/// dialog is 480 wide and about 730 high, so 560 by 900 holds it, with the menu that has a row for it.
pub fn live_with(theme: Theme, nodes: Vec<meldframe_protocol::Node>, adapters: Adapters) -> LiveRt {
    window(theme, nodes, adapters, ((560.0, 900.0), true))
}

/// The same in a window of `size` (width, height), with the adapters of the test.
pub fn live_sized(
    theme: Theme,
    nodes: Vec<meldframe_protocol::Node>,
    adapters: Adapters,
    size: (f32, f32),
) -> LiveRt {
    window(theme, nodes, adapters, (size, true))
}

/// The same with a clipboard and a file dialog that work.
pub fn live_dialog(theme: Theme, nodes: Vec<meldframe_protocol::Node>) -> LiveRt {
    live_with(theme, nodes, memory(Ok(()), Ok(Saved::Done)))
}

/// A request of the view, as a host handles it: through `ExportUi::handle`, the adapters, and the app layer.
pub fn send(rt: &mut LiveRt, out: Out) {
    rt.update(|s, _| s.out(out));
    super::rig::settle(rt);
}

/// What the app layer is told, as another front end would tell it (a selection), then draw.
pub fn tell(rt: &mut LiveRt, action: Action) {
    rt.update(|s, _| {
        s.dispatch(action);
        s.ui.sync(s.app.state().export.dialog.as_ref());
    });
    super::rig::settle(rt);
}

pub fn select(rt: &mut LiveRt, ids: &[&str]) {
    tell(
        rt,
        Action::Select {
            ids: ids.iter().map(|s| s.to_string()).collect(),
        },
    );
}

/// A change of another actor that the server ordered next: the patch of the node `id`, written as the JSON of the wire so that what
/// the app layer decodes is what a server would send.
pub fn remote_update(rt: &mut LiveRt, actor: &str, id: &str, patch: Value) {
    rt.update(|s, _| {
        s.seq += 1;
        let frame: Frame = serde_json::from_value(json!({
            "type": "event", "seq": s.seq, "actor": actor, "key": format!("b{}:0", s.seq),
            "command": {"type": "updateNode", "id": id, "patch": patch},
        }))
        .expect("an event frame");
        s.dispatch(Action::Frame {
            now_ms: 1_700_000_000_000,
            frame,
        });
        s.ui.sync(s.app.state().export.dialog.as_ref());
    });
    super::rig::settle(rt);
}

/// The clipboard texts and the files the memory adapters were asked for (empty for the null adapters).
pub fn copied(rt: &LiveRt) -> Vec<String> {
    match &rt.state.adapters {
        Adapters::Memory { clipboard, .. } => clipboard.texts(),
        Adapters::Null => Vec::new(),
    }
}

pub fn saved(rt: &LiveRt) -> Vec<(String, String, Vec<u8>)> {
    match &rt.state.adapters {
        Adapters::Memory { files, .. } => files.files(),
        Adapters::Null => Vec::new(),
    }
}
