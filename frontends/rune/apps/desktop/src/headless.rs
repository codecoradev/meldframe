//! The shell on Rune's headless side: no window, no socket. What the tests, the measurements and the agent harness
//! (`tools/snap`, E8.3.11) share, so that none of them writes it again: a runtime with the first frame run, the element tree as
//! stable JSON, and the shell rendered to a PNG by Rune's own headless renderer.
//!
//! An app spec takes its first state from a plain function, so the state to start from is handed over through a thread local
//! ([`runtime`] and [`snap`] take a function that makes it). Text is shaped with the bundled face only, so the metrics do not
//! depend on the machine.

use crate::{State, WINDOW_SIZE, spec};
use rune::{Env, Runtime};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

type Make = Rc<dyn Fn() -> State>;

thread_local! {
    static MAKE: RefCell<Option<Make>> = const { RefCell::new(None) };
}

fn init() -> State {
    let make = MAKE.with(|m| m.borrow().clone());
    make.expect("a state maker was set before the window was made")()
}

/// The shell in a headless runtime at scale 1 on the state `make` builds, with its first frames already run: the canvas reports
/// its size to the app layer after it is laid out, so the state is settled (as a window's is after a few frames) when the last
/// of them has nothing more to say.
pub fn runtime(make: impl Fn() -> State + 'static) -> Runtime<State> {
    rune::text::set_system_fonts(false);
    MAKE.with(|m| *m.borrow_mut() = Some(Rc::new(make)));
    let mut rt = rune::App::new(spec(init)).headless_runtime(WINDOW_SIZE, Env::new(true, 1.0));
    for _ in 0..SETTLE_FRAMES {
        if !rt.frame(0.0) && !rt.has_pending_input() {
            break;
        }
    }
    rt
}

/// The most frames [`runtime`] runs to settle.
const SETTLE_FRAMES: usize = 8;

/// Render the shell on the state `make` builds to the PNG `out` at scale 1, on the adapter wgpu finds (the one
/// `VK_ICD_FILENAMES` names, for a software run). The pixels are that adapter's.
pub fn snap(make: impl Fn() -> State + 'static, out: &Path) -> Result<(), String> {
    rune::text::set_system_fonts(false);
    MAKE.with(|m| *m.borrow_mut() = Some(Rc::new(make)));
    let (w, h) = WINDOW_SIZE;
    let argv = [
        "--snap".to_owned(),
        out.display().to_string(),
        "--size".to_owned(),
        format!("{}x{}", w as u32, h as u32),
        "--scale".to_owned(),
        "1".to_owned(),
    ];
    rune::App::new(spec(init))
        .args(argv)
        .try_run()
        .map_err(|e| format!("{e:?}"))
}

/// The element tree as JSON: the window size and one object for each element (`path`, `key`, `role`, `label`, `text`, `rect`
/// as x, y, width and height in points, `fill` as hex, `radius`, `opacity`, `scale` (the zoom the element is drawn at, with its
/// ancestors'), `focusable` and the index of its `parent`).
/// Floats are rounded to hundredths and colours are hex, so the text does not depend on how floats print.
pub fn tree(rt: &Runtime<State>) -> Value {
    let round = |v: f32| (f64::from(v) * 100.0).round() / 100.0;
    let elements: Vec<Value> = rt
        .elements()
        .into_iter()
        .map(|e| {
            json!({
                "path": e.path,
                "key": e.key,
                "role": e.role,
                "label": e.label,
                "text": e.text,
                "rect": e.rect.map(round),
                "fill": e.fill.hex(),
                "radius": round(e.radius),
                "opacity": round(e.opacity),
                "scale": round(e.scale),
                "focusable": e.focusable,
                "parent": e.parent,
            })
        })
        .collect();
    json!({ "window": [WINDOW_SIZE.0, WINDOW_SIZE.1], "elements": elements })
}

/// [`tree`] as pretty text with a closing newline, the text of a golden file.
pub fn tree_text(rt: &Runtime<State>) -> String {
    let mut text = serde_json::to_string_pretty(&tree(rt)).expect("json");
    text.push('\n');
    text
}
