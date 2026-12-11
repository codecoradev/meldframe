//! The pointer on the canvas as `Action::Pointer`: a press, a move, a release, a cancel and a leave at a point of the canvas, in
//! points from its top left corner. The crate decides nothing about them: what is under the point, what a drag does and what a
//! click selects is the pointer machine of the app layer (`meldframe_app::pointer_machine`, which asks `App::hit`).

use crate::camera::modifiers;
use meldframe_app::{Action, Modifiers, PointerButton, PointerInput, PointerPhase};
use rune::{Drag, Mods, Phase};

/// The canvas stamps `space: true` on the pointer actions it sends while Space is held (a press pans): the shell tracks the key
/// (`keys::on_key`) and hands the flag here as a `Cell<bool>` the shell writes and the pointer actions read each time, so the
/// machine's view of the key is always current. The shell's own state keeps a mirror (`State::space`) for what the tests read.
#[derive(Clone)]
pub struct Space(std::rc::Rc<std::cell::Cell<bool>>);

impl std::fmt::Debug for Space {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Space")
            .field("held", &self.0.get())
            .finish_non_exhaustive()
    }
}

impl Default for Space {
    fn default() -> Space {
        Space(std::rc::Rc::new(std::cell::Cell::new(false)))
    }
}

impl Space {
    /// A flag the shell writes (`set`) and the pointer actions read.
    pub fn of(cell: std::rc::Rc<std::cell::Cell<bool>>) -> Space {
        Space(cell)
    }

    /// Set the flag the pointer actions stamp.
    pub fn set(&self, held: bool) {
        self.0.set(held);
    }

    /// Whether Space is held now.
    fn held(&self) -> bool {
        self.0.get()
    }
}

fn input(
    phase: PointerPhase,
    x: f64,
    y: f64,
    modifiers: Modifiers,
    at_ms: Option<u64>,
    space: &Space,
) -> Action {
    Action::Pointer {
        input: PointerInput {
            phase,
            x,
            y,
            modifiers,
            button: PointerButton::Primary,
            touch: false,
            // A move always carries the flag, so the machine's `space` is up to date even when the press came while it was
            // held and the release lands after it went (the flag on the stored event is stale, not the gesture).
            space: space.held() || matches!(phase, PointerPhase::Move),
            at_ms,
        },
    }
}

/// The actions of one click at a point of the canvas: the press and the release, as the platform reports them.
pub fn click(x: f64, y: f64, space: &Space) -> Vec<Action> {
    [PointerPhase::Down, PointerPhase::Up]
        .into_iter()
        .map(|phase| input(phase, x, y, Modifiers::default(), None, space))
        .collect()
}

/// The pointer moving over the canvas with no button down: the hover.
pub fn hover(x: f32, y: f32, held: Mods, space: &Space) -> Action {
    input(
        PointerPhase::Move,
        f64::from(x),
        f64::from(y),
        modifiers(held),
        None,
        space,
    )
}

/// The pointer left the canvas: the hover goes, and a gesture that is going on is abandoned. `space: false` on the leave is the
/// machine's rule (a leave reads no point), and it also drops the shell's stale flag: a Space that was held when the pointer left
/// the canvas is over, so the next press pans only if Space is held again (a lost key-up is caught with the leave).
pub fn leave() -> Action {
    Action::Pointer {
        input: PointerInput {
            phase: PointerPhase::Leave,
            x: 0.0,
            y: 0.0,
            modifiers: Modifiers::default(),
            button: PointerButton::Primary,
            touch: false,
            space: false,
            at_ms: None,
        },
    }
}

/// One phase of a drag of the primary button, at the point the drag is at. A release of a gesture that Rune cancelled (Escape, the
/// window lost the focus) is a cancel, and the app layer leaves the file as it was. `at_ms` is the window's clock at the event
/// ([`now_ms`]): two clicks close in time on one node are the app layer's double click, which begins a text edit. `middle` names the
/// button that drove the drag: `tx.button() == PointerButton::Middle` (the shell opts the canvas into middle drags with
/// `pointer_buttons`, and the machine pans on a middle press).
pub fn drag(d: &Drag, held: Mods, at_ms: u64, space: &Space, middle: bool) -> Action {
    let phase = match d.phase {
        Phase::Down => PointerPhase::Down,
        Phase::Move => PointerPhase::Move,
        Phase::Up if d.cancelled() => PointerPhase::Cancel,
        Phase::Up => PointerPhase::Up,
    };
    let mut a = input(
        phase,
        f64::from(d.x),
        f64::from(d.y),
        modifiers(held),
        Some(at_ms),
        space,
    );
    if let Action::Pointer { input: i } = &mut a
        && middle
    {
        i.button = PointerButton::Middle;
    }
    a
}

/// The window's logical clock in milliseconds as the handler that has `tx` runs: what the app layer reads a double click from
/// (`PointerInput::at_ms`). It is the runtime's, so a headless run steps it with the frames it draws.
pub fn now_ms(tx: &rune::Tx) -> u64 {
    (tx.clock() * 1000.0).round().max(0.0) as u64
}
