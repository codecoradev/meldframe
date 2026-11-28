//! The document in the app layer, the parts that read no `App`: the commands of the document actions, which nodes a command touches, the selection, the text being edited, the Layers rows and how much derived state an action brings up to date.
//!
//! Every file is a function of its arguments: no state of the app, no events, no I/O and no clock. The actions
//! and the state they change are `app::document`, `app::text_edit`, `app::layers` and `app::view`, which call these.

pub mod commands;
pub mod layers;
pub mod level;
pub mod selection;
pub mod text_edit;
pub mod touched;
