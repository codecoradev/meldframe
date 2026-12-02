//! What the tests share: the real app layer behind the section, and the words the glossary avoids.
// Each test file uses some of these.
#![allow(dead_code)]

pub mod avoided;
pub mod dialogs;
pub mod live;
pub mod rig;
pub mod states;
pub mod states_dialog;
pub use rig::*;
