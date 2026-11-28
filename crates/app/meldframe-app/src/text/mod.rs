//! Where text from outside enters the app layer (rule U9): an actor, an idempotency key and a refusal code are made safe once, here.

pub(crate) mod code;
mod ids;

pub(crate) use code::code;
pub(crate) use ids::{actor, op_key};
