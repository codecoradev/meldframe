//! The synchronous seam of identity and the refusals it answers with.

use meldframe_auth::SessionLimits;
use meldframe_text::TextError;

use crate::{
    Admission, AttemptName, Grant, GrantId, GrantState, GrantTicket, IdpRevoke, LoginAttempt,
    Membership, NewLoginAttempt, NewSession, Person, PersonId, RevokeAnswer, RevokeJob, Session,
    SessionName, SignIn, Started, Subject, TierCap, TokenClaim, Workspace, WorkspaceId,
};

/// What a sign-in came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedIn {
    /// The person, new or found.
    pub person: Person,
    /// The personal workspace of the person: the one the first sign-in made.
    pub workspace: WorkspaceId,
    /// Whether this call created the person and the workspace.
    pub created: bool,
}

/// What disabling a person ended: the live sessions and the live grants, which the caller tells the authenticator and
/// the revocation bus about.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DisabledPerson {
    /// The sessions that were not ended before and are now.
    pub sessions: Vec<SessionName>,
    /// The grants that were pending or active and are revoked now.
    pub grants: Vec<GrantId>,
}

/// What a janitor pass removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Purged {
    /// Sessions that had ended or had passed a limit.
    pub sessions: usize,
    /// Login attempts that had expired.
    pub attempts: usize,
}

/// Where people, workspaces, memberships, the allow-list, sign-in sessions, login attempts and agent grants live.
/// Synchronous and `&mut self` for a write, like `Store` of the host: an adapter over a shared backend keeps its own
/// connection and enforces the same rules there (for a database: unique `(issuer, subject)`, one transaction for the
/// three rows of a first sign-in, and a partial unique index of one pending or active grant for each person and
/// client). A backend that cannot answer is [`IdentityError::Unavailable`]. Every adapter passes [`crate::contract`].
///
/// **Time and entropy are arguments.** Nothing here reads a clock or draws a random byte: a method that depends on
/// the time takes `now_ms` (milliseconds since the Unix epoch, refused as [`IdentityError::BadTime`] over `i64::MAX`,
/// which a database cannot store), and the ids, the cookie values and the secrets of a login are made by the caller. The
/// limits of a session are the arguments of the methods that judge one.
///
/// What the contract cannot test, an adapter over a shared backend must still do: when two first sign-ins of one new
/// subject race, the loser meets the unique `(issuer, subject)`, reads again and returns the person found with
/// `created: false` (never `IdTaken` or `Unavailable`); the cap of people is counted and the person inserted under one
/// lock; the cap of ten sessions, the cap of 1,000 live attempts and the caps of grants are counted and the row
/// inserted under one lock; `take_login` deletes and reads in one statement, so two callbacks of one attempt cannot
/// both get it; `touch_session` never brings an ended session back, whatever races it. `Debug` of a sign-in, a person
/// or a subject prints the subject and the name: do not log them.
pub trait IdentityStore {
    // ---- people, workspaces and the allow-list ----

    /// Put a subject on the allow-list. Idempotent.
    fn allow_subject(&mut self, subject: &Subject) -> Result<(), IdentityError>;

    /// Whether a subject is on the allow-list.
    fn is_allowed(&self, subject: &Subject) -> Result<bool, IdentityError>;

    /// Sign a subject in. A person that exists is found (and refused if disabled); otherwise [`crate::admit`] decides
    /// with the policy of the call and, when the subject is admitted, the person, the personal workspace and the owner
    /// membership are created together or not at all. An id of the call that is already taken is
    /// [`IdentityError::IdTaken`] and nothing is written.
    fn sign_in(&mut self, claim: SignIn) -> Result<SignedIn, IdentityError>;

    /// A person by id.
    fn person(&self, id: &PersonId) -> Result<Option<Person>, IdentityError>;

    /// A person by the subject that signs in as them.
    fn person_by_subject(&self, subject: &Subject) -> Result<Option<Person>, IdentityError>;

    /// A workspace by id.
    fn workspace(&self, id: &WorkspaceId) -> Result<Option<Workspace>, IdentityError>;

    /// The memberships of a person, oldest first.
    fn memberships_of(&self, person: &PersonId) -> Result<Vec<Membership>, IdentityError>;

    /// Disable a person at `now_ms`: no new sign-in, no new pending grant, every session ended
    /// ([`crate::EndReason::PersonDisabled`]) and every live grant revoked ([`crate::RevokeReason::PersonDisabled`];
    /// an approved one queues the revoke at the identity provider, a pending one owes none). A second call keeps the
    /// first time and ends nothing more. An unknown person is [`IdentityError::UnknownPerson`]. The answer lists what
    /// ended now, for the caller to tell the authenticator and the bus.
    fn disable(&mut self, person: &PersonId, now_ms: u64) -> Result<DisabledPerson, IdentityError>;

    // ---- sign-in sessions ----

    /// Begin a session at `now_ms`: `created_ms` and `last_seen_ms` are `now_ms`. The person must exist and not be
    /// disabled, and be a member of the workspace ([`IdentityError::NotAMember`]); a name that exists, whether its
    /// session ended or not, is [`IdentityError::IdTaken`]. A person has at most
    /// [`crate::MAX_SESSIONS_PER_PERSON`] sessions that hold a slot at `now_ms` (not ended and not run out of time
    /// under `limits`): when this is the eleventh, the oldest ends ([`crate::EndReason::Evicted`]) and is named in the
    /// answer, so that the caller can revoke it in the authenticator. A session that is over its limits does not
    /// count; one that began ahead of this clock (it went back) still holds its slot although a lookup does not find
    /// it yet, so that a clock stepping back and forward again cannot bring a person over ten.
    fn start_session(
        &mut self,
        new: NewSession,
        now_ms: u64,
        limits: &SessionLimits,
    ) -> Result<Started, IdentityError>;

    /// The session of this name if it is alive at `now_ms` under `limits`: not ended, and neither idle nor old enough
    /// to be over. A name that is unknown, ended or over its limits is `None`, so a caller cannot tell the three apart.
    fn find_session(
        &self,
        name: &SessionName,
        now_ms: u64,
        limits: &SessionLimits,
    ) -> Result<Option<Session>, IdentityError>;

    /// The live sessions of a person at `now_ms`, oldest first.
    fn sessions_of(
        &self,
        person: &PersonId,
        now_ms: u64,
        limits: &SessionLimits,
    ) -> Result<Vec<Session>, IdentityError>;

    /// Record that the session was used at `at_ms`: `last_seen_ms` becomes the later of the two. A session that has
    /// ended, that is over its limits at `at_ms` or that does not exist is left as it is and no error is made: a
    /// write that arrives late must never bring a session back.
    fn touch_session(
        &mut self,
        name: &SessionName,
        at_ms: u64,
        limits: &SessionLimits,
    ) -> Result<(), IdentityError>;

    /// End a session at `now_ms` ([`crate::EndReason::SignedOut`]). True when this call ended it, false when it was
    /// unknown or had ended already (the first end and its time stay).
    fn end_session(&mut self, name: &SessionName, now_ms: u64) -> Result<bool, IdentityError>;

    /// End every session of a person that has not ended ([`crate::EndReason::SignedOutEverywhere`]), the ones over
    /// their limits too. The answer names them, oldest first.
    fn end_sessions_of(
        &mut self,
        person: &PersonId,
        now_ms: u64,
    ) -> Result<Vec<SessionName>, IdentityError>;

    /// End the sessions a back-channel logout names ([`crate::EndReason::BackChannel`]), failing closed. Of the
    /// provider `issuer`, with a `sid` the sessions whose `idp_sid` is it (and, when the token has a `sub`, whose person
    /// has that subject); when no session matches, or the token has no `sid`, every session that has not ended of the
    /// person whose subject is `sub`. With neither, [`IdentityError::NoLogoutTarget`]. The answer names the sessions
    /// ended, oldest first, and is empty when nothing matched.
    fn end_for_logout(
        &mut self,
        issuer: &str,
        sub: Option<&str>,
        sid: Option<&str>,
        now_ms: u64,
    ) -> Result<Vec<SessionName>, IdentityError>;

    // ---- login attempts ----

    /// Begin a login at `now_ms`, found later by `name`, the name of its login cookie. A name that is taken is
    /// [`IdentityError::IdTaken`], and a store that already holds [`crate::MAX_LIVE_ATTEMPTS`] live attempts
    /// ([`crate::attempt_live`]) refuses with [`IdentityError::AttemptsFull`]; attempts that are no longer live do not
    /// count.
    fn begin_login(
        &mut self,
        name: &AttemptName,
        attempt: NewLoginAttempt,
        now_ms: u64,
    ) -> Result<(), IdentityError>;

    /// Read and delete the attempt of this name in one step: a second call, or a call for a name that is not there, is
    /// `None`. An attempt that has expired is given back like any other, because the login flow judges the age after it
    /// has compared the state; either way it is gone.
    fn take_login(&mut self, name: &AttemptName) -> Result<Option<LoginAttempt>, IdentityError>;

    // ---- agent grants ----

    /// Judge a verified token against the grants of its person and client, and write what that calls for. A subject
    /// with no person is [`Admission::RequiresSignIn`] (an agent path never makes one), a disabled person
    /// [`Admission::Disabled`]. Otherwise [`crate::judge`] decides: an active grant admits the token and writes its
    /// last use (at most once a minute), a pending one refuses it, a denied pair refuses it, and a token that is
    /// later than the bound of a confirmed revoke makes a new pending grant with `ticket`
    /// ([`Admission::Pending`] with `created`), unless the person or the workspace is at its cap
    /// ([`Admission::Limit`]; nothing is written).
    fn admit_token(
        &mut self,
        claim: &TokenClaim,
        ticket: &GrantTicket,
        now_ms: u64,
    ) -> Result<Admission, IdentityError>;

    /// A grant by id.
    fn grant(&self, id: &GrantId) -> Result<Option<Grant>, IdentityError>;

    /// The grants of a person, oldest first: every row, revoked ones included.
    fn grants_of(&self, person: &PersonId) -> Result<Vec<Grant>, IdentityError>;

    /// The person approves a pending grant with the cap they chose. It becomes active; when the pair has an earlier
    /// revoke its bound is the latest of the inherited one, `now_ms` and the time of that revoke
    /// ([`crate::approval_bound`]). A grant that is
    /// another person's, or unknown, is [`IdentityError::UnknownGrant`], one that is not pending
    /// [`IdentityError::WrongState`]; a disabled person is [`IdentityError::Disabled`].
    fn approve_grant(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        cap: TierCap,
        now_ms: u64,
    ) -> Result<Grant, IdentityError>;

    /// The person denies a pending grant: it is revoked ([`crate::RevokeReason::Denied`]), no call to the identity
    /// provider is owed, and its slot is free. The pair stays denied until the person allows the client again.
    fn deny_grant(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        now_ms: u64,
    ) -> Result<Grant, IdentityError>;

    /// The person revokes an active grant: it is revoked at `now_ms` ([`crate::RevokeReason::Revoked`]) and the call
    /// to the identity provider is queued, due at once. Revoking a grant that is revoked already changes nothing. A
    /// pending grant is [`IdentityError::WrongState`] (it is denied, not revoked).
    fn revoke_grant(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        now_ms: u64,
    ) -> Result<Grant, IdentityError>;

    /// The person allows a revoked client again, naming one of its revoked grants, with the cap they chose. When the
    /// pair has a pending grant, that grant is approved with this cap; when it has none, a new active grant is made
    /// with `ticket`. Either way the bound of the pair becomes the latest of its own, `now_ms` and the time of its
    /// last revoke ([`crate::allow_again_bound`]), and every call to the provider still owed for the pair is cancelled
    /// ([`IdpRevoke::Cancelled`]), so a late retry cannot revoke the new grant's refresh tokens. A pair with an active
    /// grant is [`IdentityError::WrongState`]; a new grant over a cap is [`IdentityError::GrantLimit`]; a grant that is
    /// not revoked is [`IdentityError::WrongState`].
    fn allow_again(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        cap: TierCap,
        ticket: &GrantTicket,
        now_ms: u64,
    ) -> Result<Grant, IdentityError>;

    /// The calls to the identity provider that are due at `now_ms`, earliest first, at most `limit`.
    fn due_revokes(&self, now_ms: u64, limit: usize) -> Result<Vec<RevokeJob>, IdentityError>;

    /// Record what the provider answered to the call for a grant. A confirmation is final: `confirmed_ms` is
    /// `now_ms`. Anything else counts an attempt and schedules the next by [`crate::next_retry`], or, a day after the
    /// revoke, gives up ([`IdpRevoke::Failed`]). A grant whose call is not queued (it was cancelled, or is confirmed
    /// already) is left as it is and returned, so a worker whose call was in flight when the person allowed the client
    /// again just drops its answer. An unknown grant is [`IdentityError::UnknownGrant`].
    fn record_revoke(
        &mut self,
        id: &GrantId,
        answer: RevokeAnswer,
        now_ms: u64,
    ) -> Result<Grant, IdentityError>;

    /// The person forces another call for a grant whose calls failed or are still queued: it is queued and due at
    /// `now_ms`, with its attempts counted from the start. A confirmed, cancelled or never owed call is
    /// [`IdentityError::NotRetryable`].
    fn retry_revoke(
        &mut self,
        person: &PersonId,
        id: &GrantId,
        now_ms: u64,
    ) -> Result<Grant, IdentityError>;

    // ---- the janitor ----

    /// Remove what is of no use: sessions that ended or are over their limits at `now_ms`, and login attempts that are
    /// no longer live. Grants are never removed.
    fn purge(&mut self, now_ms: u64, limits: &SessionLimits) -> Result<Purged, IdentityError>;
}

/// A refusal of the identity seam. None of them carries a text to show a person; a hidden character of a subject is
/// named by its code, never printed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityError {
    /// The issuer of a subject broke a text rule.
    BadIssuer(TextError),
    /// The subject of a subject broke a text rule.
    BadSubject(TextError),
    /// Sign-up is an allow-list and the subject is not on it.
    SignupClosed,
    /// Sign-up is open and the number of people is at its cap.
    PeopleFull,
    /// The person is disabled: no new sign-in, no new grant.
    Disabled,
    /// No such person.
    UnknownPerson,
    /// A person, a workspace, a session or a login attempt with one of the ids of the call exists already; the caller
    /// makes new ones.
    IdTaken,
    /// The backend cannot answer now (a database that is down). Retry; never read it as a refusal of the person.
    Unavailable,
    /// A time over `i64::MAX` milliseconds, which a database cannot store.
    BadTime,
    /// The identity provider's session id broke a text rule.
    BadSessionId(TextError),
    /// The person is not a member of the workspace of the session.
    NotAMember,
    /// A part of a login attempt is not in the shape a login makes.
    BadAttempt,
    /// The store holds the most live login attempts it may.
    AttemptsFull,
    /// A back-channel logout that names neither a subject nor a session.
    NoLogoutTarget,
    /// A client id that is empty, too long or not visible ASCII.
    BadClient,
    /// No such grant for this person.
    UnknownGrant,
    /// The grant is in a state that does not allow this: the state it is in.
    WrongState(GrantState),
    /// The revoke at the identity provider is in a state that cannot be retried: the state it is in.
    NotRetryable(IdpRevoke),
    /// A new live grant would pass the cap of the person or of the workspace.
    GrantLimit,
}

impl std::fmt::Display for IdentityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IdentityError::BadIssuer(e) => write!(f, "the issuer {e}"),
            IdentityError::BadSubject(e) => write!(f, "the subject {e}"),
            IdentityError::SignupClosed => write!(f, "sign-up is closed for this subject"),
            IdentityError::PeopleFull => write!(f, "the number of people is at its cap"),
            IdentityError::Disabled => write!(f, "the person is disabled"),
            IdentityError::UnknownPerson => write!(f, "no such person"),
            IdentityError::IdTaken => write!(f, "an id of this call is already taken"),
            IdentityError::Unavailable => write!(f, "the identity store is not available"),
            IdentityError::BadTime => write!(f, "the time is past what can be stored"),
            IdentityError::BadSessionId(e) => write!(f, "the session id {e}"),
            IdentityError::NotAMember => write!(f, "the person is not a member of the workspace"),
            IdentityError::BadAttempt => write!(f, "a part of the login attempt is not sound"),
            IdentityError::AttemptsFull => write!(f, "too many logins are in progress"),
            IdentityError::NoLogoutTarget => {
                write!(f, "the logout names no subject and no session")
            }
            IdentityError::BadClient => write!(f, "the client id is not sound"),
            IdentityError::UnknownGrant => write!(f, "no such grant"),
            IdentityError::WrongState(s) => write!(f, "the grant is {}", s.as_str()),
            IdentityError::NotRetryable(s) => {
                write!(f, "the revoke at the provider is {}", s.as_str())
            }
            IdentityError::GrantLimit => write!(f, "the number of grants is at its cap"),
        }
    }
}

impl std::error::Error for IdentityError {}

/// The most milliseconds a store takes as a time: `i64::MAX`, what a database column holds.
pub const MAX_TIME_MS: u64 = i64::MAX as u64;

/// A time in milliseconds that a store can keep, or [`IdentityError::BadTime`]. Every method that takes a time calls
/// this first, so a refused call writes nothing.
pub fn check_time(ms: u64) -> Result<u64, IdentityError> {
    if ms > MAX_TIME_MS {
        Err(IdentityError::BadTime)
    } else {
        Ok(ms)
    }
}
