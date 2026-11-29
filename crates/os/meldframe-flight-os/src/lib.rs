//! The file system and process side of the flight recorder (E8.5.4, rule D5), over the portable rules of
//! `meldframe-flight`: [`FsStore`], [`Recorder`] (a shared handle that is safe to use from any thread), the panic
//! hook ([`install_panic_hook`], which keeps the class and length of a message and not its text; [`PanicText`] is the
//! choice) and the support bundle folder ([`write_bundle`], and [`Recorder::write_bundle`] for the run in progress). Nothing is sent anywhere.
//!
//! # Where the desktop shell calls it (not wired yet)
//!
//! In `frontends/rune/apps/desktop`, in `main` before the window opens: `Recorder::start(dir, build, secrets)` with
//! the shell's data folder, the build id and the token it holds as a known secret, then `install_panic_hook` (or `install_panic_hook_with(.., PanicText::FirstLine)` in a build for developers). The
//! shell then calls `Recorder::event` for the actions it sends and the connection changes it sees, `sample` for the
//! tick cost, and `finish` on a clean exit. A "Save support bundle" command calls `Recorder::write_bundle` with a folder
//! the person chose. What remains, and needs the real window or the platform: a lost GPU (`Recorder::report` with
//! `ReportKind::GpuLost` from Rune's or wgpu's device lost callback), a fatal signal (`ReportKind::Signal` from a
//! platform handler, written with no allocation in the handler), and the app recovering the file after a crash: the
//! app layer already does that, because the process starts empty and the net thread loads the file from the server
//! and hands it over as `Action::Reload` (the server is the copy of record; nothing of the file is kept here).

mod bundle_fs;
mod fs;
mod fs_open;
mod hook;
mod recorder;

pub use bundle_fs::{write_bundle, write_run_bundle};
pub use fs::FsStore;
pub use hook::{PanicText, install_panic_hook, install_panic_hook_with};
pub use recorder::Recorder;
