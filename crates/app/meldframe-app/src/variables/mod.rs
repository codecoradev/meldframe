//! The Variables of the app layer, the parts that read no `App`: the panel and its picker, the manage view, the modes, the bind of a field and the Import variables dialog.
//!
//! Every file is a function of its arguments (or a small value such as `PanelKey` that says what a view was built from):
//! no state of the app, no events, no I/O and no clock. The actions and the state they change are `app::variables`,
//! `app::panel`, `app::picker`, `app::manage`, `app::manage_ui` and `app::variables_io`, which call these.

pub mod binding;
pub mod import_dialog;
pub mod manage;
pub mod manage_form;
pub mod manage_names;
pub mod modes;
pub mod panel;
pub mod picker;
pub mod variables_panel;
