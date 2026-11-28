//! The properties panel of the app layer, the parts that read no `App`: the editable values of a node, what each change does to it, the layout notes, the parse of typed text and the image fill.
//!
//! Every file is a function of its arguments: no state of the app, no events, no I/O and no clock. The actions
//! and the state they change are `app::props` (a value and a typed text) and `app::assets` (the image picker),
//! which call these.

pub mod image;
pub mod layout;
pub mod property;
pub mod typed;
pub mod values;
