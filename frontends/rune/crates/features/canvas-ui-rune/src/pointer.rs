//! The pointer on the canvas as `Action::Pointer`: a press, a move, a release, a cancel and a leave at a point of the canvas, in
//! points from its top left corner. The crate decides nothing about them: what is under the point, what a drag does and what a
//! click selects is the pointer machine of the app layer (`meldframe_app::pointer_machine`, which asks `App::hit`).

use crate::camera::modifiers;
use meldframe_app::{Action, Modifiers, PointerButton, PointerInput, PointerPhase};
use rune::{Drag, Mods, Phase};

fn input(phase: PointerPhase, x: f64, y: f64, modifiers: Modifiers) -> Action {
    Action::Pointer {
        input: PointerInput {
            phase,
            x,
            y,
            modifiers,
            button: PointerButton::Primary,
            touch: false,
            space: false,
            at_ms: None,
        },
    }
}

/// The actions of one click at a point of the canvas: the press and the release, as the platform reports them.
pub fn click(x: f64, y: f64) -> Vec<Action> {
    [PointerPhase::Down, PointerPhase::Up]
        .into_iter()
        .map(|phase| input(phase, x, y, Modifiers::default()))
        .collect()
}

/// The pointer moving over the canvas with no button down: the hover.
pub fn hover(x: f32, y: f32, held: Mods) -> Action {
    input(
        PointerPhase::Move,
        f64::from(x),
        f64::from(y),
        modifiers(held),
    )
}

/// The pointer left the canvas: the hover goes, and a gesture that is going on is abandoned.
pub fn leave() -> Action {
    input(PointerPhase::Leave, 0.0, 0.0, Modifiers::default())
}

/// One phase of a drag of the primary button, at the point the drag is at. A release of a gesture that Rune cancelled (Escape, the
/// window lost the focus) is a cancel, and the app layer leaves the file as it was.
pub fn drag(d: &Drag, held: Mods) -> Action {
    let phase = match d.phase {
        Phase::Down => PointerPhase::Down,
        Phase::Move => PointerPhase::Move,
        Phase::Up if d.cancelled() => PointerPhase::Cancel,
        Phase::Up => PointerPhase::Up,
    };
    input(phase, f64::from(d.x), f64::from(d.y), modifiers(held))
}
