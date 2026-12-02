//! The command palette and the shortcut sheet of the Rune front end, drawn from the data of the app layer (E8.3.10).
//!
//! The crate holds no state of the product and no key table (U2; the one `?` literal of the sheet's card is a deliberate exception,
//! explained in `sheet.rs`): the sheet is the groups that `meldframe_app::keys::sheet` writes
//! from the key table, and the palette is the entries that `App::palette` gives for a query. A view here draws what it is given and
//! reports what the person did through the handlers the shell passes.

mod chip;
mod palette;
mod rows;
mod sheet;

pub use palette::{Handlers, Palette};
pub use sheet::Sheet;
