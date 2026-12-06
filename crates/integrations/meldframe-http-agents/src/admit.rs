//! The grant half of the bearer resolver (ADR-0022, slice 15c): what a verified token asks of the grant table, the call
//! to the table on a blocking thread, and the principal or the refusal the answer comes to.

use crate::bearer::Entropy;
use meldframe_auth::{AuthError, Denial, Identity};
use meldframe_identity::{
    Admission, ClientId, Grant, GrantId, GrantTicket, IdentityStore, Subject, TierCap, TokenClaim,
};
use meldframe_module::RiskTier;
use meldframe_oidc::{AccessToken, TierSet};
use meldframe_principal::{Principal, Tiers};
use std::sync::{Arc, Mutex};

/// What a verified token asks of the grant table: whose it is, the client and the issue time, and the id a grant takes
/// if the token makes one. Built once and moved to the blocking thread.
pub(crate) struct Asked {
    claim: TokenClaim,
    ticket: GrantTicket,
}

impl Asked {
    /// The question of `access`, a token of `issuer`. A subject or a client that the grant table cannot hold (a hidden
    /// character in a `sub`, say) is a token to refuse, with the code of the rule: `Err` is that code.
    pub(crate) fn of(
        issuer: &str,
        access: &AccessToken,
        entropy: &Entropy,
    ) -> Result<Asked, &'static str> {
        let subject =
            Subject::new(issuer, access.subject()).map_err(|_| "access_token_sub_unusable")?;
        let client =
            ClientId::new(access.client_id()).map_err(|_| "access_token_client_unusable")?;
        let iat_ms = access.issued_at().saturating_mul(1000);
        Ok(Asked {
            claim: TokenClaim {
                subject,
                client,
                iat_ms,
            },
            ticket: GrantTicket {
                id: GrantId::from_entropy(&entropy()),
                name: None,
            },
        })
    }
}

/// Asks the grant table about the token at `now_ms`, on a blocking thread: a store may block (the Postgres adapter runs
/// on a runtime of its own), and the call must never be driven by a task of the server's. `Err` is a reason for the log,
/// and every `Err` is an outage to the caller: the table could not say, so nobody is let in and nobody is told the token
/// is wrong.
///
/// The future may be dropped while the blocking call runs (the server gives a call a time limit); the call finishes
/// and a pending grant it made stays, which the next token of the pair finds, so no budget is spent and nothing is lost.
pub(crate) async fn ask<S: IdentityStore + Send + 'static>(
    store: &Arc<Mutex<S>>,
    asked: Asked,
    now_ms: u64,
) -> Result<Admission, String> {
    let store = Arc::clone(store);
    let done = tokio::task::spawn_blocking(move || {
        let mut store = store
            .lock()
            .map_err(|_| "the identity store lock is poisoned".to_owned())?;
        store
            .admit_token(&asked.claim, &asked.ticket, now_ms)
            .map_err(|e| e.to_string())
    })
    .await;
    match done {
        Ok(answer) => answer,
        Err(_) => Err("the identity store call did not finish".to_owned()),
    }
}

/// The identity an answer of the table comes to, or the refusal it is. Only an active grant admits.
pub(crate) fn identity(admission: Admission, access: &AccessToken) -> Result<Identity, AuthError> {
    let grant = match admission {
        Admission::Active(grant) => grant,
        Admission::Pending { .. } => return Err(AuthError::Denied(Denial::GrantPending)),
        // A disabled person's grants are revoked, so the pair is as a revoked one is: ended, and the person's to undo.
        Admission::Revoked(_) | Admission::Disabled => {
            return Err(AuthError::Denied(Denial::GrantRevoked));
        }
        Admission::RequiresSignIn => return Err(AuthError::Denied(Denial::GrantRequiresSignIn)),
        Admission::Limit => return Err(AuthError::Denied(Denial::GrantLimit)),
    };
    let principal = Principal::agent(
        grant.workspace.as_str(),
        grant.actor(),
        tiers(&grant, access),
    );
    // A socket opened with this token ends when it expires.
    Ok(Identity::new(principal).with_expiry(access.expires_at().saturating_mul(1000)))
}

/// The tiers a call with `access` may reach in `grant`: the cap of the grant, and with the tier words required only
/// those the token names too (never more than the cap, whatever the token says).
fn tiers(grant: &Grant, access: &AccessToken) -> Tiers {
    let cap: TierCap = grant.cap;
    let cap = TierSet::new(
        cap.contains(RiskTier::Read),
        cap.contains(RiskTier::Change),
        cap.contains(RiskTier::Delete),
    );
    let held = access.effective_tiers(cap);
    let mut list = Vec::new();
    for (has, tier) in [
        (held.read(), RiskTier::Read),
        (held.change(), RiskTier::Change),
        (held.delete(), RiskTier::Delete),
    ] {
        if has {
            list.push(tier);
        }
    }
    Tiers::of(&list)
}
