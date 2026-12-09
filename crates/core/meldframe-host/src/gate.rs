//! The admission gate (ADR-0010): authorisation by tier policy, quota and shape checks for every op,
//! then a [`Permit`] per admitted op.

mod admission;
mod admit;
mod facts;
mod permit;

pub use admission::{Admission, Report};
pub use admit::Gate;
pub use facts::NodeFacts;
pub use permit::Permit;
