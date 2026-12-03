//! The keys of the parts, which the tests ask the tree for. Not an interface for a host.

pub const ALERTS: &str = "banner-region-alert";
pub const STATUSES: &str = "banner-region-status";
pub const RETRY: &str = "banner-retry";
pub const RELOAD: &str = "banner-reload";
pub const TOAST_REGION: &str = "toast-region";
pub const TOAST_CLOSE: &str = "toast-close";
pub const EMPTY: &str = "empty-state";
pub const ADD_FRAME: &str = "add-frame";
pub const ERROR_PAGE: &str = "error-page";
pub const ERROR_TITLE: &str = "error-title";
pub const ERROR_DETAIL: &str = "error-detail";
pub const ERROR_AGAIN: &str = "error-again";

/// The key of the banner `id`.
pub fn banner(id: &str) -> String {
    format!("banner-{id}")
}

/// The key of the toast shown as number `id`: a new message is a new element, so the same words said twice are read again.
pub fn toast(id: u64) -> String {
    format!("notice-{id}")
}
