//! What the tests share: the data of the app layer as fixtures.
// Each test file uses some of these.
#![allow(dead_code)]

pub mod avoided;
pub mod fixtures;
pub mod live;
pub mod rig;
pub mod states;
#[allow(unused_imports)]
pub use rig::*;

/// A value of the model from the JSON the fixtures write, so a field the model drops or renames stops the test.
pub fn value<T: serde::de::DeserializeOwned>(v: serde_json::Value) -> T {
    serde_json::from_value(v).expect("the fixture is the model's")
}

pub const CLAUDE: &str = "agent:claude";
pub const CURSOR: &str = "agent:cursor";
pub const ADA: &str = "person:ada";

/// The key of a part of a lane, of a batch, of a checkpoint: what the panel makes from the actor, the actor and key prefix, the id.
pub fn lk(kind: &str, actor: &str) -> String {
    activity_ui_rune::keys::lane(kind, actor)
}
pub fn bk(kind: &str, actor: &str, prefix: &str) -> String {
    activity_ui_rune::keys::batch(kind, actor, prefix)
}
pub fn ck(kind: &str, id: &str) -> String {
    activity_ui_rune::keys::checkpoint(kind, id)
}
