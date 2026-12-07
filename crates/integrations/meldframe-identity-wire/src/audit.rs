//! What the host plugs into the grants routes: the auth log of a person's decision and the approvals of an agent whose
//! grant ended.

use meldframe_http_approvals::Approver;
use meldframe_http_grants::{Audit, Event, OnEnded};
use meldframe_http_oidc::AuthLog;
use meldframe_identity::Grant;
use meldframe_identity_pg::{EventKind, NewEvent};
use std::sync::Arc;

/// Writes each decision of a person about a grant to the auth log (`auth_events`): ids and fixed words only. A log that
/// cannot be written is a line on the standard error that says so and nothing of the event; the decision is made.
pub(crate) fn audit(log: Arc<dyn AuthLog>) -> Audit {
    Arc::new(move |event: &Event| {
        let kind = EventKind::ALL
            .iter()
            .copied()
            .find(|k| k.as_str() == event.kind);
        let written = kind
            .and_then(|kind| NewEvent::new(kind, event.code))
            .map(|e| {
                e.of_person(&event.person)
                    .in_workspace(&event.workspace)
                    .about_grant(&event.grant)
            })
            .map(|e| log.record(&e, event.at_ms));
        if !matches!(written, Some(Ok(_))) {
            eprintln!(
                "meldframe-identity-wire: a decision on a grant was not written to the auth log"
            );
        }
    })
}

/// A grant that a decision ended denies the approvals its agent (`agent:<grant id>`) still has open in its workspace,
/// so that an approval of an agent whose access was taken away cannot be answered or used afterwards. Called on the
/// blocking pool, and safe to repeat.
pub(crate) fn on_ended(approver: Arc<dyn Approver>) -> OnEnded {
    Arc::new(move |grant: &Grant| {
        approver.deny_open_of(grant.workspace.as_str(), &grant.actor());
    })
}
