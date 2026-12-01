//! What the tests share: the data of the app layer as fixtures.
// Each test file uses some of these.
#![allow(dead_code)]

pub mod fixtures;

/// A value of the model from the JSON the fixtures write, so a field the model drops or renames stops the test.
pub fn value<T: serde::de::DeserializeOwned>(v: serde_json::Value) -> T {
    serde_json::from_value(v).expect("the fixture is the model's")
}
