//! One control of the kit on a page of its own, in one state and one theme, for a headless run.
//!
//! The tests of the crate keep an element tree golden of every state of every control, and `meldframe-snap --kit <scene>` renders the
//! same scene to a tree dump and a PNG (E8.3.11), so that an agent reads the same dump the golden holds. A scene names a control, a
//! theme and a state of the six of `/?states`: default, hover, pressed, focus, disabled and selected. Hover, pressed and focus are
//! the forced states of the kit (`State`), so a scene needs no pointer; a state a control has no meaning for (a field is never
//! selected) is not a scene.

// The scan embeds `GLOSSARY.md` from the root of the repository, outside the crate, so it is a test tool and not part of what ships: a
// test of this crate, or the `glossary-scan` feature that a view crate's tests ask for in their dev-dependencies.
#[cfg(any(test, feature = "glossary-scan"))]
pub mod glossary;
mod kind;
mod run;
mod scenes;
mod state;
pub mod words;

pub use kind::{Kind, Six, TALL, WINDOW};
pub use run::{dump, dump_of, parse, runtime, snap, snap_spec};
pub use scenes::view;
pub use state::Gallery;
