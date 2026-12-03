//! The keys of the parts, which the tests ask the tree for. Not an interface for a host.

pub const ALERTS: &str = "banner-region-alert";
pub const STATUSES: &str = "banner-region-status";
pub const RETRY: &str = "banner-retry";
pub const RELOAD: &str = "banner-reload";

/// The key of the banner `id`.
pub fn banner(id: &str) -> String {
    format!("banner-{id}")
}
