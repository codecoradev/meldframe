//! The geometry of the canvas in the app layer, the parts that read no `App`: where a drop lands, what a resize or a drawn box comes to, the arrow keys, the overlay of handles and the canvas's way to its boxes.
//!
//! Every file is a function of its arguments, or holds a little state of its own that it is given what it needs
//! for (`canvas::CanvasLayout`): no `AppState`, no events, no replica and no clock. The actions that apply what
//! these decide are `app::gesture`, `app::interact`, `app::canvas` and `app::hit`, and the pointer machine that
//! asks them is `pointer_machine`.

pub mod arrow;
pub mod canvas;
pub mod canvas_overlay;
pub mod draw;
pub mod drop;
pub(crate) mod drop_order;
pub mod handle;
pub mod multi;
pub mod nudge;
pub mod resize;
