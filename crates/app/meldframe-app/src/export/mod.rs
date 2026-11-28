//! The export of a frame in the app layer, the parts that read no `App`: the plan and the state of a PNG export and of a capture, the rectangle and size of an image, and the Export dialog.
//!
//! None of it holds an `AppState`, an event list or a replica, and nothing reads a clock or does I/O: time comes in
//! as a number. The actions that use these are `app::export`, `app::raster` and `app::variables_io`.

pub mod dialog;
pub mod jobs;
pub mod png;
pub mod raster;
