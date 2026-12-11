//! The controls the Rune views share, on `rune-kit` (E8.3.1): a button, an icon button, a field, a multi-line field, a switch, a segmented control, tabs, a tooltip, a menu, a popover and a dialog.
//!
//! Each is a builder that ends in `build(&kit) -> El` with the kit of `bound::kit(theme)`; none reads a colour, size or duration of
//! its own, and none holds state of the product (U2): a control is given what it shows and what a press or a commit does.
//!
//! The six states of `/?states` (default, hover, pressed, focus, disabled, selected) are the live ones of the runtime (the pointer
//! over it, held down, keyboard focus) and, for a gallery or a golden, the forced ones (`State`): `selected` is a toggle button
//! that is on, an icon button that is pressed, and a switch that is on. A control has a name and a role in the accessibility
//! tree (an empty label falls back to the control's own word), and a hit area of 24 points or more.

#[macro_use]
mod macros;

mod button;
mod dialog;
mod field;
mod icon_button;
mod menu;
mod popover;
mod segmented;
mod support;
mod swatch;
mod switch;
mod tabs;
mod textarea;
pub mod tooltip;

pub use button::{Button, Size, Variant};
pub use dialog::Dialog;
pub use field::{Commit, Field, FieldSize};
pub use icon_button::IconButton;
pub use menu::{Item as MenuItem, Menu, Placement};
pub use popover::Popover;
pub use rune_kit::{ControlSize, Kit, State};
pub use segmented::{Segment, Segmented};
pub use support::mount;
pub(crate) use support::{name, theme_of, tinted};
pub use swatch::{drawable, swatch};
pub use switch::Switch;
pub use tabs::{Badge, Tab, Tabs};
pub use textarea::TextArea;
