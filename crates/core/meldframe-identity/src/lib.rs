//! People, workspaces, memberships, sign-in sessions, login attempts and agent grants (E2.1, E2.2, ADR-0022): who a
//! person is to the product, how they stay signed in, and which agents act for them.
//!
//! A person is a Meldframe id (`per_` and 20 base32 characters) tied to one subject of one issuer; the id, never the
//! email and never the subject, is what an actor string holds (`person:<id>`), so a change of provider rewrites no
//! history and no actor carries personal data. A workspace has an owner and members; in M2 each person has one personal
//! workspace and no other. Sign-up is an allow-list of subjects by default; open sign-up is a switch with a cap.
//!
//! A session is an opaque cookie whose SHA-256 is the key of its row, under an idle and an absolute limit and at most
//! ten live ones for a person. A login attempt is the state, the nonce and the verifier of one login, read once. A grant
//! ties a person to an agent's OAuth client: pending until the person approves it, active, or revoked, with one live
//! grant for each pair, caps for a person and a workspace, and a deny that lifts only when the identity provider has
//! confirmed a revoke or the person allows the client again. The pure rules that decide a token against them are [`judge`].
//!
//! The crate is the rules and the seam: [`IdentityStore`] is synchronous, like `Store` of the host, and the memory
//! adapter [`MemoryIdentity`] is the one a test uses. The Postgres adapter (`meldframe-identity-pg`) passes the same contract,
//! which is the cargo feature `contract` and the macro `store_contract!`. [`IdentitySessions`] is the
//! `SessionLookup` of `meldframe-auth` over a store. Portable: no I/O, no async, no clock and no randomness of its own.
//! A caller brings the entropy of the ids and secrets and the time of every call that depends on it.
//!
//! What it does not hold: the sign-in flow, the routes and the cookie, the calls to the identity provider (it queues
//! them and records the answers), the erasure of a person's name and subject, and any wording: a refusal is a value and
//! the caller words it.

mod attempt;
mod digest;
mod grant;
mod grant_rules;
mod ids;
mod lookup;
mod memory;
mod model;
mod session;
mod signup;
mod store;
mod words;

#[cfg(feature = "contract")]
pub mod contract;

pub use attempt::{
    ATTEMPT_LIFE_MS, AttemptName, AttemptSecret, LoginAttempt, MAX_LIVE_ATTEMPTS, MAX_RETURN_TO,
    NewLoginAttempt, ReturnTo, SECRET_LEN, attempt_live,
};
pub use digest::{DIGEST_LEN, SECRET_ENTROPY, WeakEntropy, is_digest, sha256_hex};
pub use grant::{
    Admission, ClientHash, ClientId, Grant, GrantState, GrantTicket, IdpRevoke, LABEL_FALLBACK,
    LAST_USED_EVERY_MS, MAX_CLIENT_ID, MAX_GRANTS_PER_PERSON, MAX_GRANTS_PER_WORKSPACE, MAX_LABEL,
    RevokeAnswer, RevokeJob, RevokeReason, TierCap, TokenClaim, grant_label,
};
pub use grant_rules::{
    LEEWAY_MS, REVOKE_BACKOFF_MS, REVOKE_GIVE_UP_MS, Verdict, allow_again_bound, approval_bound,
    held_back, judge, last_used_due, next_retry, pair_bound, slot_free,
};
pub use ids::{BadId, GrantId, ID_ENTROPY, NewIds, PersonId, WorkspaceId};
pub use lookup::IdentitySessions;
pub use memory::MemoryIdentity;
pub use model::{MAX_ISSUER, MAX_SUBJECT, Membership, Person, Role, Subject, Workspace};
pub use session::{
    EndReason, Ended, MAX_SESSIONS_PER_PERSON, MAX_SID, NewSession, Session, SessionName,
    SessionSecret, Started,
};
pub use signup::{
    DEFAULT_MAX_PEOPLE, MAX_DISPLAY_NAME, PERSONAL_WORKSPACE_NAME, SignIn, SignupPolicy, admit,
};
pub use store::{
    DisabledPerson, IdentityError, IdentityStore, MAX_TIME_MS, Purged, SignedIn, check_time,
};
