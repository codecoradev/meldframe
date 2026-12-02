//! What the tests share: a host that plays the shell of the field (the real app layer, the draft, a log of what the field sent) in
//! a headless window, and the golden check.
#![allow(dead_code)]

use meldframe_app::{Action, App, Effect, Event, Frame};
use meldframe_protocol::{Command, Node};
use meldframe_ui_rune::bound::Theme;
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, col, el};
use serde_json::json;
use text_edit_ui_rune::{TextUi, field};

/// The state of the window: the real app layer, the draft, and what happened to them.
pub struct Host {
    pub app: App,
    pub ui: TextUi,
    pub theme: Theme,
    /// Every action the field sent, as the app layer got it.
    pub sent: Vec<Action>,
    /// The commands of every op the app layer sent to the server, in order.
    pub ops: Vec<Command>,
    /// The codes of the refusals the app layer raised, in order.
    pub refused: Vec<String>,
    /// How many times `TextEditChanged` was raised.
    pub changed: usize,
    seq: u64,
}

pub type Rt = Runtime<Host>;

impl Host {
    /// Dispatch an action as the shell does: effects are carried out (an op is confirmed at once, as a server that accepts it would),
    /// events are read, and the draft follows the app layer.
    pub fn act(&mut self, action: Action) {
        let effects = self.app.dispatch(action);
        for effect in effects {
            if let Effect::SendOps { ops } = effect {
                for op in ops {
                    self.ops.push(op.command.clone());
                    self.seq += 1;
                    self.app.dispatch(Action::Frame {
                        now_ms: 0,
                        frame: Frame::Event {
                            seq: self.seq,
                            actor: "person:ada".into(),
                            key: Some(op.key),
                            command: op.command,
                        },
                    });
                }
            }
        }
        self.settle_events();
    }

    /// An op of another actor that the server ordered next.
    pub fn remote(&mut self, command: Command) {
        self.seq += 1;
        self.app.dispatch(Action::Frame {
            now_ms: 1,
            frame: Frame::Event {
                seq: self.seq,
                actor: "agent:claude".into(),
                key: Some(format!("remote-{}", self.seq)),
                command,
            },
        });
        self.settle_events();
    }

    fn settle_events(&mut self) {
        for event in self.app.take_events() {
            match event {
                Event::TextEditChanged {} => self.changed += 1,
                Event::Refused { code } => self.refused.push(code),
                _ => {}
            }
        }
        self.ui.sync(self.app.state());
    }

    pub fn node_text(&self, id: &str) -> String {
        self.app
            .nodes()
            .iter()
            .find(|n| n.id == id)
            .map(|n| n.text.clone())
            .expect("the node")
    }
}

/// Set the size of a text node's letters (a helper because `ui-literals` reads `font_size = <number>` as a literal in a view crate).
pub fn set_size(node: &mut Node, size: f64) {
    node.font_size = size;
}

/// A page of 600 by 400 with two texts (one of 200 by 24 at 40, 60), a long one and a rectangle.
pub fn nodes() -> Vec<Node> {
    let size = 16;
    serde_json::from_value(json!([
        {"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 600, "h": 400},
        {"id": "t1", "type": "text", "name": "Title", "parentId": "root", "x": 40, "y": 60, "w": 200, "h": 24,
         "text": "Hello", "fontSize": size},
        {"id": "t2", "type": "text", "name": "Other", "parentId": "root", "x": 40, "y": 120, "w": 200, "h": 24,
         "text": "Other", "fontSize": size},
        {"id": "r1", "type": "rect", "name": "Box", "parentId": "root", "x": 300, "y": 60, "w": 100, "h": 40}
    ]))
    .expect("the fixture parses")
}

fn view(s: &Host, _: &mut Cx<Host>) -> El {
    // The canvas stands in for the shell's: a box the layer covers, with the field in it.
    let canvas = el().key("canvas").grow(1.0).w_full().children(field(
        &s.ui,
        &s.app,
        s.theme,
        |s: &mut Host| s.ui.edit_mut(),
        |s: &mut Host, action| {
            s.sent.push(action.clone());
            s.act(action);
        },
    ));
    col().w_full().h_full().child(canvas)
}

/// The window, 600 by 400, with the app layer on the fixture and no edit open.
pub fn window(theme: Theme) -> Rt {
    window_on(theme, nodes())
}

pub fn window_on(theme: Theme, nodes: Vec<Node>) -> Rt {
    rune::text::set_system_fonts(false);
    let mut app = App::new("person:ada", "c0", 1, nodes, 0).expect("the app loads");
    app.dispatch(Action::Connected { now_ms: 0 });
    app.take_events();
    let host = Host {
        app,
        ui: TextUi::default(),
        theme,
        sent: Vec::new(),
        ops: Vec::new(),
        refused: Vec::new(),
        changed: 0,
        seq: 0,
    };
    let mut rt = Runtime::new(
        host,
        view,
        (600.0, 400.0),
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

/// Send an action as the shell would, then draw.
pub fn act(rt: &mut Rt, action: Action) {
    rt.update(|s, _| s.act(action));
    settle(rt);
}

pub fn begin(rt: &mut Rt, id: &str) {
    act(
        rt,
        Action::TextEdit {
            op: meldframe_app::TextEditOp::Begin { id: id.into() },
        },
    );
}

pub fn press(rt: &mut Rt, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    settle(rt);
}

pub fn type_text(rt: &mut Rt, text: &str) {
    press(rt, Key::Text(text.into()), Mods::default());
}

/// The primary shortcut modifier: Command on macOS, Control elsewhere (where Rune sets both flags).
pub fn cmd() -> Mods {
    Mods {
        cmd: true,
        ..Mods::default()
    }
}

pub fn element<S>(rt: &Runtime<S>, key: &str) -> Option<rune::ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
}

/// Compare the tree dump with the golden `name`, byte for byte; `MELDFRAME_UPDATE_GOLDEN=1` writes it.
pub fn golden<S: 'static>(name: &str, rt: &Runtime<S>) {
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
