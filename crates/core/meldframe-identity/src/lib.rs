//! People, workspaces and memberships (E2.1, ADR-0022): who a person is to the product, apart from how they signed in.
//!
//! A person is a Meldframe id (`per_` and 20 base32 characters) tied to one subject of one issuer; the id, never the
//! email and never the subject, is what an actor string holds (`person:<id>`), so a change of provider rewrites no
//! history and no actor carries personal data. A workspace has an owner and members; in M2 each person has one personal
//! workspace and no other. Sign-up is an allow-list of subjects by default; open sign-up is a switch with a cap.
//!
//! The crate is the rules and the seam: [`IdentityStore`] is synchronous, like `Store` of the host, and the memory
//! adapter [`MemoryIdentity`] is the one a test uses. The Postgres adapter (a later slice) passes the same contract,
//! which is the cargo feature `contract` and the macro `store_contract!`. Portable: no I/O, no async, no clock and no
//! randomness of its own. A caller brings the entropy of the ids ([`NewIds::from_entropy`]) and the time of a disable.
//!
//! What it does not hold: sessions, grants and login attempts (the next slice), the erasure of a person's name and
//! subject, and any wording: a refusal is a value and the caller words it.

mod ids;
mod memory;
mod model;
mod signup;
mod store;

#[cfg(feature = "contract")]
pub mod contract;

pub use ids::{BadId, ID_ENTROPY, NewIds, PersonId, WorkspaceId};
pub use memory::MemoryIdentity;
pub use model::{MAX_ISSUER, MAX_SUBJECT, Membership, Person, Role, Subject, Workspace};
pub use signup::{
    DEFAULT_MAX_PEOPLE, MAX_DISPLAY_NAME, PERSONAL_WORKSPACE_NAME, SignIn, SignupPolicy, admit,
};
pub use store::{IdentityError, IdentityStore, SignedIn};
