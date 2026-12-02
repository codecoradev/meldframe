//! The scripted input of a state: a list of steps replayed on the headless window before the dump. A step is an object with one
//! key, which names what it does (the format is in the crate doc of `main.rs`).

use meldframe_app::{Action, KeyFocus, KeyInput};
use meldframe_desktop::State;
use rune::Runtime;
use serde::Deserialize;

/// One step of a script.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// A press and a release of the pointer at a point of the window, in points from its top left corner.
    Click([f32; 2]),
    /// A click at a point of the canvas: in points from the canvas's top left corner (the bar above it is not counted), which
    /// is the world origin at the home camera and the screen point the camera maps otherwise.
    ClickCanvas([f32; 2]),
    /// The primary button goes down at a point of the canvas (points from its top left corner, the screen, not the world: the
    /// camera maps it). With `move_canvas` and `up_canvas` it makes a drag, and a gesture in progress is in the dump.
    DownCanvas([f32; 2]),
    /// The pointer moves to a point of the canvas, with the button down when `down_canvas` was the last step, else a hover.
    MoveCanvas([f32; 2]),
    /// The primary button goes up at a point of the canvas.
    UpCanvas([f32; 2]),
    /// A click on the middle of the element with this key (`move`, `undo`).
    Press(String),
    /// A key press sent as `Action::Key`: the name of a key (focus on the page, no modifier), or a whole `KeyInput`.
    Key(Key),
    /// Any action of the app layer, as its JSON reads (`{"type": "select", "ids": ["r1"]}`).
    Action(Box<Action>),
}

/// A key of a script: a name, or the whole `KeyInput` of the app layer.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Key {
    Name(String),
    Input(KeyInput),
}

impl Key {
    fn input(self) -> KeyInput {
        match self {
            Key::Input(input) => input,
            Key::Name(key) => KeyInput {
                key,
                code: String::new(),
                modifiers: Default::default(),
                repeat: false,
                composing: false,
                focus: KeyFocus::Page,
            },
        }
    }
}

/// The steps of a script text: a JSON list.
pub fn parse(text: &str) -> Result<Vec<Step>, String> {
    serde_json::from_str(text).map_err(|e| format!("the script is not a list of steps: {e}"))
}

/// Where the canvas starts in the window: the top left corner of the element `canvas-host`. Under the bar it is below the bar;
/// under the editor layout it is where the open cards leave room.
fn canvas_origin(rt: &Runtime<State>) -> (f32, f32) {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("canvas-host"))
        .map_or((0.0, 0.0), |e| (e.rect[0], e.rect[1]))
}

fn click(rt: &mut Runtime<State>, x: f32, y: f32) {
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
}

/// Run the steps in order on the window, one frame after each. The first step that cannot run ends the replay with a message.
pub fn replay(rt: &mut Runtime<State>, steps: &[Step]) -> Result<(), String> {
    for (i, step) in steps.iter().enumerate() {
        let n = i + 1;
        run_step(rt, n, step.clone())?;
        // A fill springs to its colour over a few frames: the dump is of the window at rest, not mid-spring.
        rt.settle_all();
        rt.frame(0.0);
    }
    Ok(())
}

fn run_step(rt: &mut Runtime<State>, n: usize, step: Step) -> Result<(), String> {
    match step {
        Step::Click([x, y]) => click(rt, x, y),
        Step::ClickCanvas([x, y]) => {
            let (ox, oy) = canvas_origin(rt);
            click(rt, x + ox, y + oy)
        }
        Step::DownCanvas([x, y]) => {
            let (ox, oy) = canvas_origin(rt);
            rt.pointer_down(x + ox, y + oy);
            rt.frame(0.0);
        }
        Step::MoveCanvas([x, y]) => {
            let (ox, oy) = canvas_origin(rt);
            rt.pointer_move(x + ox, y + oy);
            rt.frame(0.0);
        }
        Step::UpCanvas([x, y]) => {
            let (ox, oy) = canvas_origin(rt);
            rt.pointer_up(x + ox, y + oy);
            rt.frame(0.0);
        }
        Step::Press(key) => {
            let (x, y) = rt
                .find(&key)
                .ok_or_else(|| format!("step {n}: no element keyed {key:?} in the window"))?;
            click(rt, x, y);
        }
        Step::Key(key) => send(rt, Action::Key { input: key.input() }),
        Step::Action(action) => send(rt, *action),
    }
    Ok(())
}

fn send(rt: &mut Runtime<State>, action: Action) {
    rt.update(|state, _| state.act(action));
    rt.frame(0.0);
}
