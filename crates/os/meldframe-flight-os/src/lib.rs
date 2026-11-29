//! The file system side of the flight recorder (E8.5.4, rule D5), over the portable rules of `meldframe-flight`:
//! [`FsStore`], the directory store (folders 0700 and files 0600 on Unix, no link followed), and [`Recorder`], a shared
//! handle on the recorder of this process that is safe to use from any thread. Nothing is sent anywhere. The next slice
//! adds the panic hook and the support bundle folder.

mod fs;
mod fs_open;
mod recorder;

pub use fs::FsStore;
pub use recorder::Recorder;
