//! The gate an approved op is admitted through, and the guard that holds its flag up.

use meldframe_host::Gate;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A gate that [`Approvals::submit`] can admit an approved op through. It is a `Gate` (it derefs to one, so
/// `submit`, `submit_with` and `used` work as usual) with a flag of its own that only `submit` sets.
#[derive(Debug)]
pub struct ApprovalGate {
    pub(super) gate: Gate,
    pub(super) once: Arc<AtomicBool>,
}

impl ApprovalGate {
    /// At most `limit` admitted ops per workspace, as [`Gate::quota`].
    pub fn quota(mut self, limit: u64) -> Self {
        self.gate = self.gate.quota(limit);
        self
    }
}

impl std::ops::Deref for ApprovalGate {
    type Target = Gate;
    fn deref(&self) -> &Gate {
        &self.gate
    }
}

impl std::ops::DerefMut for ApprovalGate {
    fn deref_mut(&mut self) -> &mut Gate {
        &mut self.gate
    }
}

/// Holds a gate's flag up and drops it again, also when a policy or a facts call panics in between.
pub(super) struct Lift<'a>(&'a AtomicBool);

impl<'a> Lift<'a> {
    pub(super) fn new(flag: &'a AtomicBool) -> Self {
        flag.store(true, Ordering::SeqCst);
        Lift(flag)
    }
}

impl Drop for Lift<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}
