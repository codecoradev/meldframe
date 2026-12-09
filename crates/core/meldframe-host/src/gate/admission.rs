//! The admitted op sealed with its permit, and the report of a batch the gate admitted.

use super::Permit;
use crate::Op;

/// One admitted op sealed with its permit. Only the gate builds one and the fields are private, so an
/// op cannot be paired with another op's permit, and the room takes the whole value.
#[derive(Debug)]
pub struct Admission {
    pub(super) op: Op,
    pub(super) permit: Permit,
}

impl Admission {
    /// The admitted op.
    pub fn op(&self) -> &Op {
        &self.op
    }

    /// The permit the gate gave the op.
    pub fn permit(&self) -> &Permit {
        &self.permit
    }

    pub(crate) fn into_parts(self) -> (Op, Permit) {
        (self.op, self.permit)
    }
}

/// What the gate admitted: every op of the batch, in order.
#[derive(Debug)]
pub struct Report {
    pub admitted: Vec<Admission>,
}
