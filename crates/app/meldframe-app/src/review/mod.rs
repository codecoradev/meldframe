//! Review and checkpoints in the app layer, the parts that read no `App`: the record of the ops the server confirmed, the plans of a revert and a restore, and the checkpoint list as the server sent it.
//!
//! None of it holds an `AppState`, an event list or a replica, and nothing reads a clock or does I/O. The actions
//! that use these are `app::review`, `app::checkpoints`, `app::activity` and `app::confirm_ui`.

pub mod checkpoints;
pub mod record;
