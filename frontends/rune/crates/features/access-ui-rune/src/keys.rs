//! The keys of the parts of the screens, which the tests ask the tree for. The keys of a row are made from its id (a grant's or an
//! approval's, which the app layer checked for shape), never from its place.

/// The row of buttons.
pub const BAR: &str = "access-bar";
pub const OPEN_APPROVALS: &str = "open-approvals";
pub const OPEN_AGENTS: &str = "open-agents";
pub const SIGN_OUT: &str = "sign-out";

/// The status region of a screen.
pub const MESSAGE: &str = "access-message";

/// The key of the Connected agents dialog and of the Approvals dialog (the kit adds `-dialog`).
pub const AGENTS: &str = "agents";
pub const APPROVALS: &str = "approvals";

/// The key of a part of a grant's row: `kind` is `grant`, `tier-<tier>` for a switch, or the action's word for a button.
pub fn grant(kind: &str, id: &str) -> String {
    format!("{kind}-{id}")
}

/// The key of a part of an approval's row.
pub fn approval(kind: &str, id: &str) -> String {
    format!("{kind}-{id}")
}
