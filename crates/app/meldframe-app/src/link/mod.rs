//! The live connection in the app layer, the parts that read no `App`: the timing of attempts and silence (with the seed of the jitter of a wait), the retries of a refused op and the retry of a refused subscribe.
//!
//! These hold the counts and the clocks (time comes in as a number) and decide what to do next; none holds an
//! `AppState`, an event list or a replica. The actions that carry them out are `app::link`, `app::frames`
//! and `app::retry`.

pub mod jitter;
pub mod retry;
pub mod subscribe;
pub mod timing;
