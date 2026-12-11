//! The file list over HTTP and MCP (ADR-0029): `GET` and `POST /v1/files`, `PATCH` and `DELETE /v1/files/{file}`, and the
//! tools `list_files`, `create_file`, `rename_file` and `delete_file`.
//!
//! [`install`] is the one call the binary makes: it builds the service over the server's [`FileOps`], adds the tools it
//! lists to the MCP list and returns the routes to merge. Both transports end in the same four methods of the service, so a
//! route and a tool cannot answer differently.
//!
//! Who may call: any credential of the workspace whose tier covers the tool, read through [`crate::Check`] with the caller's
//! principal on every call (a person's `Ask` is `Auto`, a tier outside an agent's cap is `Deny`). The reads and writes of a
//! person come from the page with the session cookie, so a write also takes the `Origin` rule of `Shared::page_caller`. A
//! delete asks the policy and hands it to the server, which asks the owner for an agent's (`approval_required`) and writes
//! the call log; the other calls are written to the call log by the server too. Every answer is `no-store`.
//!
//! The workspace is the credential's, never an argument; another workspace's file is `not_found`.

mod ids;
mod module;
mod routes;
mod service;
mod tools;
mod wire;

pub use module::{
    CREATE_DESCRIPTION, CREATE_TOOL, DELETE_DESCRIPTION, DELETE_TOOL, FilesModule,
    LIST_DESCRIPTION, LIST_TOOL, RENAME_DESCRIPTION, RENAME_TOOL,
};
pub use service::{FileFail, FileOps, Policies, install, policies};
pub use tools::input_schema;
