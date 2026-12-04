//! The cases every adapter of `IdentityStore` passes, and `store_contract!` that runs them as tests.
//!
//! An adapter's test file calls [`store_contract!`](crate::store_contract) with a function that returns a fresh,
//! empty store, or `None` when its backend is not available (a Postgres adapter without `DATABASE_URL`): the cases
//! then skip, loudly, unless `MELDFRAME_REQUIRE_PG` is set, which makes a missing backend a failure (CI sets it).
//! Each case gets its own store. The cases cover people and the allow-list, sign-in sessions and the ways they end,
//! login attempts, grants, the deny of a pair with its four named scenarios, the revoke queue and time, so a
//! backend that passes them reads ADR-0022 as the memory adapter does.

mod attempts;
mod fixtures;
mod grant_revoke;
mod grant_scenarios;
mod grants;
mod logout;
mod macros;
mod people;
mod sessions;
mod time;

pub use attempts::*;
pub use grant_revoke::*;
pub use grant_scenarios::*;
pub use grants::*;
pub use logout::*;
pub use people::*;
pub use sessions::*;
pub use time::*;
