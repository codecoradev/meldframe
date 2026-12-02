//! The pointer on the canvas as `Action::Pointer`: a press, a move, a release, a cancel and a leave at a point of the canvas, in
//! points from its top left corner. The crate decides nothing about them: what is under the point, what a drag does and what a
//! click selects is the pointer machine of the app layer (`meldframe_app::pointer_machine`, which asks `App::hit`).

use crate::camera::modifiers;
use meldframe_app::{Action, Modifiers, PointerButton, PointerInput, PointerPhase};
use rune::{Drag, Mods, Phase};

fn input(phase: PointerPhase, x: f64, y: f64, modifiers: Modifiers, at_ms: Option<u64>) -> Action {
    Action::Pointer {
        input: PointerInput {
            phase,
            x,
            y,
            modifiers,
            button: PointerButton::Primary,
            touch: false,
            space: false,
            at_ms,
        },
    }
}

/// The actions of one click at a point of the canvas: the press and the release, as the platform reports them.
pub fn click(x: f64, y: f64) -> Vec<Action> {
    [PointerPhase::Down, PointerPhase::Up]
        .into_iter()
        .map(|phase| input(phase, x, y, Modifiers::default(), None))
        .collect()
}

/// The pointer moving over the canvas with no button down: the hover.
pub fn hover(x: f32, y: f32, held: Mods) -> Action {
    input(
        PointerPhase::Move,
        f64::from(x),
        f64::from(y),
        modifiers(held),
        None,
    )
}

/// The pointer left the canvas: the hover goes, and a gesture that is going on is abandoned.
pub fn leave() -> Action {
    input(PointerPhase::Leave, 0.0, 0.0, Modifiers::default(), None)
}

/// One phase of a drag of the primary button, at the point the drag is at. A release of a gesture that Rune cancelled (Escape, the
/// window lost the focus) is a cancel, and the app layer leaves the file as it was. `at_ms` is the window's clock at the event
/// ([`now_ms`]): two clicks close in time on one node are the app layer's double click, which begins a text edit.
pub fn drag(d: &Drag, held: Mods, at_ms: u64) -> Action {
    let phase = match d.phase {
        Phase::Down => PointerPhase::Down,
        Phase::Move => PointerPhase::Move,
        Phase::Up if d.cancelled() => PointerPhase::Cancel,
        Phase::Up => PointerPhase::Up,
    };
    input(
        phase,
        f64::from(d.x),
        f64::from(d.y),
        modifiers(held),
        Some(at_ms),
    )
}

/// The window's logical clock in milliseconds as the handler that has `tx` runs: what the app layer reads a double click from
/// (`PointerInput::at_ms`). It is the runtime's, so a headless run steps it with the frames it draws.
pub fn now_ms(tx: &rune::Tx) -> u64 {
    (tx.clock() * 1000.0).round().max(0.0) as u64
}
