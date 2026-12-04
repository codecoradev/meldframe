//! The in-memory adapter of `IdentityStore`: people, workspaces, sessions, login attempts and grants kept in maps.

mod attempts;
mod grants;
mod seam;
mod sessions;
mod state;

pub use state::MemoryIdentity;
use state::SessionRow;
