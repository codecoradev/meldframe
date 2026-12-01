//! The rig of the tests that go through the real app layer: the section over an `App` that holds a file, with the kit's page mount and
//! no window system. A press goes to the app as the action it is, and the effects the app asks of a shell are kept.

use export_ui_rune::{Out, Props, section};
use meldframe_app::{Action, App, Effect, Event};
use meldframe_ui_rune::bound::{self, Theme};
use meldframe_ui_rune::controls::mount;
use rune::{Cx, El, Env, Runtime, col};
use serde_json::{Value, json};

/// The actor of the window.
pub const OWN: &str = "person:ada";

pub struct Live {
    pub theme: Theme,
    pub app: App,
    /// What the controls sent, as `Debug` text.
    pub sent: Vec<String>,
    /// The effects the app asked of the shell, in order.
    pub effects: Vec<Effect>,
    pub events: Vec<Event>,
}

pub type LiveRt = Runtime<Live>;

fn view(s: &Live, cx: &mut Cx<Live>) -> El {
    let k = bound::shared_kit(s.theme);
    let st = s.app.state();
    let mut page = col().w_full();
    let props = Props {
        theme: s.theme,
        export: &st.export,
        limits: &st.limits,
    };
    if let Some(section) = section(props, |s: &mut Live, out| match out {
        Out::Action(a) => {
            s.sent.push(format!("{a:?}"));
            let fx = s.app.dispatch(a);
            s.effects.extend(fx);
            s.events.extend(s.app.take_events());
        }
    }) {
        page = page.child(section);
    }
    mount(cx, &k, page, Vec::new())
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

/// A connected app over `nodes`, behind the section at the width of the right card (360).
pub fn live(theme: Theme, nodes: Vec<meldframe_protocol::Node>) -> LiveRt {
    rune::text::set_system_fonts(false);
    let mut app = App::new(OWN, "test", 1, nodes, 0).expect("the file loads");
    app.dispatch(Action::Connected { now_ms: 0 });
    let live = Live {
        theme,
        app,
        sent: Vec::new(),
        effects: Vec::new(),
        events: Vec::new(),
    };
    let mut rt = Runtime::new(
        live,
        view,
        (360.0, 600.0),
        Env::new(theme == Theme::Dark, 1.0),
    );
    super::rig::settle(&mut rt);
    rt
}

/// What the app layer is told, as another front end would tell it (a selection, a change from outside), then draw.
pub fn tell(rt: &mut LiveRt, action: Action) {
    rt.update(|s, _| {
        let fx = s.app.dispatch(action);
        s.effects.extend(fx);
        s.events.extend(s.app.take_events());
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
