//! The rules that decide a token against the grants of a (person, client) pair, and the schedule of the revoke at the
//! identity provider (ADR-0022).
//!
//! Pure: the time is an argument, and an adapter calls these and writes what they say, so the memory adapter and the
//! Postgres adapter cannot read the ADR differently.
//!
//! The deny is the heart of it. A token that is not revoked at the provider before `exp` stays good, and a refresh
//! token mints a new one with a later `iat` and no new consent, so `iat` alone cannot tell a refresh from a consent.
//! A pair therefore stays denied after a revoke until the provider has confirmed it (`confirmed_ms`) or the person
//! allows the client again, and every later grant of the pair carries the bound of the earlier ones (`not_before_ms`):
//! a token issued at or before it, with a leeway for the clocks of the two machines, never acts as that grant, whichever
//! row of the pair is newest.

use crate::{Grant, GrantId, GrantState};

/// The leeway for the difference between the clocks of Meldframe and the provider, added to a bound: a token is held
/// back when its `iat` is at or before the bound plus this. A clock that is off the other way can only make a
/// legitimate token look like a new consent, which makes a pending grant the person approves.
pub const LEEWAY_MS: u64 = 60_000;

/// The wait before the next call to the provider after the first failure, the second, and so on; the last step repeats.
pub const REVOKE_BACKOFF_MS: [u64; 5] = [5_000, 30_000, 300_000, 1_800_000, 7_200_000];

/// The calls to the provider go on for this long after the revoke (a day) and then stop as failed.
pub const REVOKE_GIVE_UP_MS: u64 = 24 * 3_600_000;

/// Whether a token issued at `iat_ms` is held back by `bound`: `iat_ms` is at or before the bound plus
/// [`LEEWAY_MS`]. No bound holds nothing back.
pub fn held_back(bound: Option<u64>, iat_ms: u64) -> bool {
    bound.is_some_and(|b| iat_ms <= b.saturating_add(LEEWAY_MS))
}

/// The bound a new grant of the pair inherits: the largest `confirmed_ms` and `not_before_ms` of its rows, or `None`
/// when no row of the pair has either. A confirmation is the moment the provider's refresh tokens were gone, and an
/// earlier bound is one an Allow again set; the larger of the two holds more tokens back, which is the safe side.
pub fn pair_bound(pair: &[Grant]) -> Option<u64> {
    pair.iter()
        .flat_map(|g| [g.confirmed_ms, g.not_before_ms])
        .flatten()
        .max()
}

/// What the grants of a pair say of a token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict<'a> {
    /// The live grant is active and the token is later than its bound.
    Active(&'a Grant),
    /// The live grant is pending, and the token is later than its bound.
    Pending(&'a Grant),
    /// The pair is denied: the token is held back by the bound, or the newest grant is revoked and not confirmed.
    Refused(&'a Grant),
    /// No grant stands in the way: the token makes a new pending grant that inherits this bound.
    New {
        /// The bound of the new grant.
        not_before_ms: Option<u64>,
    },
}

/// Judge a token issued at `iat_ms` against the rows of one (person, client) pair, oldest first.
///
/// A live row (pending or active) is the newest of its pair; the token is held back when it is not later than the bound
/// of the whole pair, which a live row's own bound already holds (so a token from before a revoke never acts as a later
/// grant, whichever row is newest), and otherwise the row says what it is. With no
/// live row the newest row is revoked and decides: unconfirmed, the pair stays denied (a refresh token minted while the
/// provider was down looks like a new consent, so nothing but a confirmed revoke or an Allow again lifts it);
/// confirmed, a token later than the bound of the whole pair is a new consent and makes a pending grant, and any other
/// stays refused until it expires.
pub fn judge(pair: &[Grant], iat_ms: u64) -> Verdict<'_> {
    let bound = pair_bound(pair);
    if let Some(live) = pair.iter().rev().find(|g| g.state.is_live()) {
        if held_back(bound, iat_ms) {
            return Verdict::Refused(live);
        }
        return match live.state {
            GrantState::Pending => Verdict::Pending(live),
            _ => Verdict::Active(live),
        };
    }
    let Some(newest) = pair.last() else {
        return Verdict::New {
            not_before_ms: None,
        };
    };
    if newest.confirmed_ms.is_some() && !held_back(bound, iat_ms) {
        Verdict::New {
            not_before_ms: bound,
        }
    } else {
        Verdict::Refused(newest)
    }
}

/// The latest time a row of the pair was revoked, or `None` when none was. A bound is never earlier than this: a token
/// minted at or before a revoke must not act as a later grant even when the clock of Meldframe went back between the
/// revoke and the approval.
fn last_revoked(pair: &[Grant], except: Option<&GrantId>) -> Option<u64> {
    pair.iter()
        .filter(|g| Some(&g.id) != except)
        .filter_map(|g| g.revoked_ms)
        .max()
}

/// The bound of grant `id` once the person approves it at `now_ms`. A pair with an earlier revoke holds back every
/// token issued up to the time of the approval, the inherited bound or the time of that revoke, whichever is latest (the
/// legitimate agent refreshes and goes on); a first grant of a pair has no bound.
pub fn approval_bound(pair: &[Grant], id: &GrantId, now_ms: u64) -> Option<u64> {
    let earlier = pair
        .iter()
        .any(|g| &g.id != id && g.state == GrantState::Revoked);
    let inherited = pair_bound(pair);
    if earlier {
        let floor = last_revoked(pair, Some(id)).unwrap_or(0);
        Some(inherited.unwrap_or(0).max(now_ms).max(floor))
    } else {
        inherited
    }
}

/// The bound of a grant the person makes by pressing Allow again at `now_ms`: the latest of the pair's bound, the time of
/// the act and the time of its last revoke. No confirmation exists on this path, which is why the time of the act is
/// the bound.
pub fn allow_again_bound(pair: &[Grant], now_ms: u64) -> u64 {
    let floor = last_revoked(pair, None).unwrap_or(0);
    pair_bound(pair).unwrap_or(0).max(now_ms).max(floor)
}

/// When the next call to the provider is due after `attempts` calls that did not confirm, the last at `now_ms`, for a
/// grant revoked at `revoked_ms`; `None` when that time is more than [`REVOKE_GIVE_UP_MS`] after the revoke.
pub fn next_retry(revoked_ms: u64, attempts: u32, now_ms: u64) -> Option<u64> {
    let step = usize::try_from(attempts.saturating_sub(1)).map_or(usize::MAX, |n| n);
    let wait = REVOKE_BACKOFF_MS[step.min(REVOKE_BACKOFF_MS.len() - 1)];
    let due = now_ms.saturating_add(wait);
    (due <= revoked_ms.saturating_add(REVOKE_GIVE_UP_MS)).then_some(due)
}

/// Whether the time a grant was last used is due a write at `now_ms`: never written, or a minute old.
pub fn last_used_due(last_used_ms: Option<u64>, now_ms: u64) -> bool {
    last_used_ms.is_none_or(|l| now_ms.saturating_sub(l) >= crate::LAST_USED_EVERY_MS)
}

/// Whether one more live grant fits under the caps, given how many the person and the workspace have.
pub fn slot_free(person_live: usize, workspace_live: usize) -> bool {
    person_live < crate::MAX_GRANTS_PER_PERSON && workspace_live < crate::MAX_GRANTS_PER_WORKSPACE
}
