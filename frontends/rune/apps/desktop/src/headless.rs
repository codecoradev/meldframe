//! The shell on Rune's headless side, with no window and no socket, for the tests and the agent harness.
//!
//! The shell on Rune's headless side: no window, no socket. What the tests, the measurements and the agent harness
//! (`tools/snap`, E8.3.11) share, so that none of them writes it again: a runtime with the first frame run, the element tree as
//! stable JSON, and the shell rendered to a PNG by Rune's own headless renderer.
//!
//! An app spec takes its first state from a plain function, so the state to start from is handed over through a thread local
//! ([`runtime`] and [`snap`] take a function that makes it). Text is shaped with the bundled face only, so the metrics do not
//! depend on the machine.

use crate::editor::{Root, spec};
use crate::{State, WINDOW_SIZE};

pub use crate::tree::{tree, tree_sized, tree_text};
use rune::{Env, Runtime};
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
    runtime_of(Root::Bar, WINDOW_SIZE, make)
}

/// [`runtime`] for a root view and a window size.
pub fn runtime_of(
    root: Root,
    window: (f32, f32),
    make: impl Fn() -> State + 'static,
) -> Runtime<State> {
    rune::text::set_system_fonts(false);
    MAKE.with(|m| *m.borrow_mut() = Some(Rc::new(make)));
    let mut rt = rune::App::new(spec(root, init)).headless_runtime(window, Env::new(true, 1.0));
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
    snap_of(Root::Bar, WINDOW_SIZE, make, out)
}

/// [`snap`] for a root view and a window size.
pub fn snap_of(
    root: Root,
    window: (f32, f32),
    make: impl Fn() -> State + 'static,
    out: &Path,
) -> Result<(), String> {
    rune::text::set_system_fonts(false);
    MAKE.with(|m| *m.borrow_mut() = Some(Rc::new(make)));
    let (w, h) = window;
    let argv = [
        "--snap".to_owned(),
        out.display().to_string(),
        "--size".to_owned(),
        format!("{}x{}", w as u32, h as u32),
        "--scale".to_owned(),
        "1".to_owned(),
    ];
    rune::App::new(spec(root, init))
        .args(argv)
        .try_run()
        .map_err(|e| format!("{e:?}"))
}
