//! The rig of the tests of the Design side of the right card: the editor root over the real app layer in a headless Rune window,
//! with the keys and presses a person makes, and the ops the shell kept for the transport.

use meldframe_app::{Action, Effect, Frame};
use meldframe_desktop::State;
use meldframe_desktop::editor::Root;
use meldframe_desktop::headless;
use meldframe_protocol::{Command, Node, NodePatch, Variables};
use rune::{ElementInfo, Key, KeyEvent, Mods, Runtime};
use serde_json::{Value, json};

pub type Rt = Runtime<State>;

/// Tall enough that the right card shows both panels with no scroll: a press is at the place the tree reports.
pub const WINDOW: (f32, f32) = (1440.0, 2000.0);

/// A page with a rectangle, a twin, a text and a row frame.
pub fn file() -> Vec<Node> {
    serde_json::from_value(json!([
        {"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560},
        {"id": "r1", "type": "rect", "name": "Box", "parentId": "root", "x": 10.5, "y": 20, "w": 100, "h": 50},
        {"id": "r2", "type": "rect", "name": "Twin", "parentId": "root", "x": 200, "y": 20, "w": 100, "h": 50},
        {"id": "row", "type": "frame", "name": "Row", "parentId": "root", "x": 0, "y": 100, "w": 300, "h": 120,
         "layout": "row", "gap": 8, "padding": 4},
        {"id": "kid", "type": "rect", "name": "Kid", "parentId": "row", "w": 40, "h": 40},
        {"id": "t1", "type": "text", "name": "Title", "parentId": "root", "x": 400, "y": 10, "w": 100, "h": 30, "text": "Hi"}
    ]))
    .expect("the nodes parse")
}

fn command(v: Value) -> Command {
    serde_json::from_value(v).expect("a command")
}

/// A collection `look` of two modes, `light` and `dark`, with the colour `bg` and the number `round`, as the server holds them: the
/// file is loaded with them, so an op of another actor on them is one the server could have taken.
pub fn variables() -> Variables {
    serde_json::from_value(json!({
        "collections": [{"id": "c1", "name": "look",
            "modes": [{"id": "light", "name": "Light"}, {"id": "dark", "name": "Dark"}]}],
        "variables": [
            {"id": "bg", "collection": "c1", "name": "bg", "type": "color",
             "values": {"light": "#ffffff", "dark": "#101010"}},
            {"id": "round", "collection": "c1", "name": "round", "type": "number",
             "values": {"light": 4, "dark": 12}}
        ]
    }))
    .expect("the variables parse")
}

/// The state every window starts from: the file and the variables as loaded, a live connection and `select` selected.
pub fn state(select: Vec<String>) -> State {
    state_of(file(), select)
}

/// [`state`] over a file of the test's own.
pub fn state_of(nodes: Vec<Node>, select: Vec<String>) -> State {
    let mut state = State::with_nodes(Vec::new(), false);
    state.act(Action::Reload {
        now_ms: 0,
        nodes,
        variables: variables(),
        seq: 0,
        applied: Vec::new(),
    });
    state.act(Action::Connected { now_ms: 0 });
    state.act(Action::Select { ids: select });
    state
}

/// The editor root over [`state`] with `select` selected.
pub fn window(select: &[&str]) -> Rt {
    window_on(select, false)
}

/// Taller still: the Export section is under the Properties panel of a frame, which is under the Variables section, and the card
/// scrolls in a real window, so a test that presses its buttons gives the card the room instead of scrolling it.
pub const TALL: (f32, f32) = (1440.0, 2600.0);

/// [`window`] tall enough for the Export section.
pub fn window_tall(select: &[&str]) -> Rt {
    window_sized(select, false, TALL)
}

/// [`window`] over a file of the test's own.
pub fn window_with(nodes: Vec<Node>, select: &[&str]) -> Rt {
    let ids: Vec<String> = select.iter().map(|s| (*s).to_owned()).collect();
    let mut rt = headless::runtime_of(Root::Editor, WINDOW, move || {
        state_of(nodes.clone(), ids.clone())
    });
    settle(&mut rt);
    rt
}

/// [`window`] on a Mac (Command is the primary modifier) or elsewhere (Control is).
pub fn window_on(select: &[&str], mac: bool) -> Rt {
    window_sized(select, mac, WINDOW)
}

fn window_sized(select: &[&str], mac: bool, size: (f32, f32)) -> Rt {
    let ids: Vec<String> = select.iter().map(|s| (*s).to_owned()).collect();
    let mut rt = headless::runtime_of(Root::Editor, size, move || {
        let mut s = state(ids.clone());
        s.set_mac(mac);
        s
    });
    settle(&mut rt);
    rt
}

/// Whether the accessibility tree says the control keyed `key` is pressed in (a toggle that is on).
pub fn pressed(rt: &Rt, key: &str) -> Option<bool> {
    let tree = rt.accessibility_tree();
    let (_, node) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.author_id() == Some(key))?;
    node.toggled().map(|t| t == rune::accesskit::Toggled::True)
}

/// A PNG of `w` by `h` pixels of one grey, as the server would hold an uploaded image.
pub fn png_bytes(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Grayscale);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("a png header");
    writer
        .write_image_data(&vec![90u8; (w * h) as usize])
        .expect("png data");
    drop(writer);
    out
}

pub fn settle(rt: &mut Rt) {
    for _ in 0..4 {
        rt.frame(0.0);
    }
    rt.settle_all();
    rt.frame(0.0);
}

/// Send actions the way the shell does, then draw.
pub fn act(rt: &mut Rt, actions: Vec<Action>) {
    rt.update(|s, _| actions.into_iter().for_each(|a| s.act(a)));
    settle(rt);
}

pub fn element(rt: &Rt, key: &str) -> Option<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

#[track_caller]
pub fn must(rt: &Rt, key: &str) -> ElementInfo {
    element(rt, key).unwrap_or_else(|| panic!("no element keyed {key}"))
}

pub fn all_keys(rt: &Rt) -> Vec<String> {
    rt.elements().into_iter().filter_map(|e| e.key).collect()
}

pub fn focused(rt: &Rt) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

/// Whether the element `inner` lies inside the element `outer`.
pub fn inside(inner: &ElementInfo, outer: &ElementInfo) -> bool {
    inner.rect[0] >= outer.rect[0]
        && inner.rect[1] >= outer.rect[1]
        && inner.rect[0] + inner.rect[2] <= outer.rect[0] + outer.rect[2] + 0.01
        && inner.rect[1] + inner.rect[3] <= outer.rect[1] + outer.rect[3] + 0.01
}

/// The editor of the field whose root is keyed `field`: the element keyed `input` below it.
#[track_caller]
pub fn input(rt: &Rt, field: &str) -> ElementInfo {
    let root = must(rt, field);
    rt.elements()
        .into_iter()
        .find(|e| {
            e.key.as_deref() == Some("input") && e.path.starts_with(&format!("{}/", root.path))
        })
        .unwrap_or_else(|| panic!("no input in {field}"))
}

/// The text a field shows.
pub fn shown(rt: &Rt, field: &str) -> String {
    input(rt, field).text.unwrap_or_default()
}

/// A press and a release on the element keyed `key`.
#[track_caller]
pub fn click(rt: &mut Rt, key: &str) {
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("no element keyed {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

pub fn press(rt: &mut Rt, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    settle(rt);
}

/// Click the editor of `field`, select what it holds and type `text` over it. Nothing is committed.
pub fn enter(rt: &mut Rt, field: &str, text: &str) {
    let editor = input(rt, field);
    let (x, y) = (editor.rect[0] + 2.0, editor.rect[1] + editor.rect[3] / 2.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
    rt.key(KeyEvent {
        key: Key::Command('a'),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    });
    settle(rt);
    press(rt, Key::Text(text.into()));
}

/// The commands of the ops the shell has for the transport, in order.
pub fn ops(rt: &Rt) -> Vec<Command> {
    ops_of(&rt.state)
}

/// [`ops`] of a state that has no window.
pub fn ops_of(state: &State) -> Vec<Command> {
    state
        .outbox()
        .iter()
        .flat_map(|e| match e {
            Effect::SendOps { ops } => ops.iter().map(|o| o.command.clone()).collect(),
            _ => Vec::new(),
        })
        .collect()
}

/// An op of another actor, as the server brings it: the app layer works it into the file.
pub fn from_another_actor(seq: u64, command: Command) -> Action {
    Action::Frame {
        now_ms: seq,
        frame: Frame::Event {
            seq,
            actor: "agent:claude".into(),
            key: Some(format!("other:{seq}")),
            command,
        },
    }
}

pub fn patch(id: &str, patch: NodePatch) -> Command {
    Command::UpdateNode {
        id: id.into(),
        patch,
    }
}

/// An action as the JSON of the wire writes it, so that what the app layer decodes is what a server would send.
pub fn action(v: Value) -> Action {
    serde_json::from_value(v).expect("an action")
}

/// The header of batch `n` of `actor` as the server's list sends it.
pub fn header(n: u32, actor: &str, prefix: &str, note: Option<&str>) -> Value {
    json!({"n": n, "rev": n, "actor": actor, "keyPrefix": prefix, "tool": "apply_commands", "commands": 1, "written": 1,
        "atomic": false, "firstSeq": 1, "lastSeq": 1, "atMs": 1_700_000_000_000u64, "note": note, "review": "unreviewed"})
}

/// The list of batches arrives.
pub fn batches(headers: Vec<Value>, unreviewed: u32, can_review: bool) -> Action {
    action(
        json!({"type": "batchesLoaded", "page": {"batches": headers, "hasMore": false,
        "unreviewedCount": unreviewed, "canReview": can_review}}),
    )
}

/// The list of checkpoints arrives: one manual checkpoint of the actor `by` for each name, newest last.
pub fn checkpoints(names: &[&str], can_create: bool) -> Action {
    let rows: Vec<Value> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            json!({"n": i + 1, "seq": 10 * (i + 1), "kind": "manual", "label": name, "by": "person:ada", "atMs": 1_700_000_000_000u64})
        })
        .collect();
    action(json!({"type": "checkpointsLoaded", "checkpoints": rows, "canCreate": can_create}))
}

/// An op of `actor` that adds the frame `id` named `name`, as batch `prefix` of that actor made it (the batch frame follows).
pub fn remote_add(seq: u64, actor: &str, prefix: &str, id: &str, name: &str) -> Action {
    action(
        json!({"type": "frame", "nowMs": 1_700_000_000_000u64, "frame": {"type": "event", "seq": seq, "actor": actor,
        "key": format!("{prefix}:0"),
        "command": {"type": "addNode", "node": {"id": id, "type": "frame", "name": name, "parentId": null}}}}),
    )
}

/// The header of a batch arrives in the live frame of the server.
pub fn batch_frame(header: Value, unreviewed: u32) -> Action {
    action(json!({"type": "frame", "nowMs": 1_700_000_000_000u64,
        "frame": {"type": "batch", "header": header, "unreviewedCount": unreviewed}}))
}

/// Whether `effect` is the one named `name` (the first word of its `Debug`).
pub fn is_effect(effect: &Effect, name: &str) -> bool {
    format!("{effect:?}").starts_with(name)
}

/// The tab of the right card opened by a press on its name, as a person opens it.
pub fn open_activity(rt: &mut Rt) {
    click(rt, "tab-activity");
}

/// The elements of the subtree rooted at the element keyed `key`, as the text of a golden: the tree of the whole window is too big to
/// read in a diff, and what a test of one panel means to pin is the panel.
pub fn subtree_text(rt: &Rt, key: &str) -> String {
    let root = must(rt, key).path;
    let elements: Vec<Value> = meldframe_desktop::headless::tree(rt)["elements"]
        .as_array()
        .expect("elements")
        .iter()
        .filter(|e| {
            let path = e["path"].as_str().unwrap_or_default();
            path == root || path.starts_with(&format!("{root}/"))
        })
        .cloned()
        .collect();
    let mut text = serde_json::to_string_pretty(&elements).expect("json");
    text.push('\n');
    text
}

/// A golden of the subtree keyed `key`, after a check that two windows made the same way give the same text.
pub fn golden_subtree(name: &str, key: &str, make: impl Fn() -> Rt) {
    let first = subtree_text(&make(), key);
    assert_eq!(first, subtree_text(&make(), key), "{name} is not stable");
    super::golden(name, first.as_bytes());
}

/// The text of the element keyed `text` below the element keyed `key` (a region that holds a line only while it has one).
pub fn text_under(rt: &Rt, key: &str) -> Option<String> {
    let root = element(rt, key)?.path;
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("text") && e.path.starts_with(&format!("{root}/")))
        .and_then(|e| e.text)
}
