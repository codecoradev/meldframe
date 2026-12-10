//! The service both transports call: the policy of the caller, the checks of the input, the call on the blocking pool and
//! the answer as JSON. The server's side is [`FileOps`].

use super::ids::new_id;
use super::module::{CREATE_TOOL, DELETE_TOOL, LIST_TOOL, RENAME_TOOL};
use super::routes;
use super::tools;
use super::wire::entry;
use crate::adapter::Fail;
use crate::mcp::Extra;
use crate::{Check, Failure, Reply, Shared, check_of, valid_file};
use axum::http::StatusCode;
use files_store::{Cursor, FileEntry, FileError, MAX_PAGE, Page, Removed, Title, page_limit};
use meldframe_host::{Principal, Refusal};
use meldframe_module::{Policy, Registry, RiskTier};
use serde_json::{Value, json};
use std::sync::Arc;

/// Why a call of the server's file list failed: the store's answer, or a failure of the call (an approval, a refusal).
#[derive(Debug)]
pub enum FileFail {
    Store(FileError),
    Call(Failure),
}

impl From<FileError> for FileFail {
    fn from(e: FileError) -> Self {
        FileFail::Store(e)
    }
}

/// What the server does for the file list. Every method blocks, so the service runs it on the blocking pool; the workspace
/// is the principal's. The server writes the call log (a call is one entry, its tool the one of this module) and, for a
/// delete, asks the owner when the caller is an agent (`policy` is what the caller's principal reads for [`DELETE_TOOL`]).
pub trait FileOps: Send + Sync {
    fn list(&self, who: &Principal, limit: usize, after: Option<&Cursor>)
    -> Result<Page, FileFail>;
    fn create(
        &self,
        who: &Principal,
        file: &str,
        title: Option<&Title>,
    ) -> Result<FileEntry, FileFail>;
    fn rename(
        &self,
        who: &Principal,
        file: &str,
        title: Option<&Title>,
    ) -> Result<FileEntry, FileFail>;
    fn delete(&self, who: &Principal, file: &str, policy: Policy) -> Result<Removed, FileFail>;
}

/// What the registry says for each of the four tools, read once at start.
#[derive(Debug, Clone)]
pub struct Policies {
    pub list: Option<Policy>,
    pub create: Option<Policy>,
    pub rename: Option<Policy>,
    pub delete: Option<Policy>,
}

/// The policies of `registry` for the four tools.
pub fn policies(registry: &Registry) -> Policies {
    Policies {
        list: registry.policy_for(LIST_TOOL),
        create: registry.policy_for(CREATE_TOOL),
        rename: registry.policy_for(RENAME_TOOL),
        delete: registry.policy_for(DELETE_TOOL),
    }
}

/// The checks of the four tools, asked with the caller's principal on every call.
struct Checks {
    list: Check,
    create: Check,
    rename: Check,
    delete: Check,
}

pub(crate) struct Files {
    shared: Arc<Shared>,
    ops: Arc<dyn FileOps>,
    checks: Checks,
}

impl std::fmt::Debug for Files {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Files").finish_non_exhaustive()
    }
}

/// Wire the file list: the service is built over `ops`, the tools whose registry policy lets them be listed are added to
/// `list` (the delete is listed under `Auto` and under `Ask`, because an agent's delete is the approval path; the others
/// only under `Auto`) and the routes come back to merge into the router.
pub fn install(
    shared: &Arc<Shared>,
    ops: Arc<dyn FileOps>,
    list: &mut Vec<Arc<dyn Extra>>,
    policy: Policies,
) -> axum::Router {
    let files = Arc::new(Files {
        shared: shared.clone(),
        ops,
        checks: Checks {
            list: check_of(RiskTier::Read, policy.list),
            create: check_of(RiskTier::Change, policy.create),
            rename: check_of(RiskTier::Change, policy.rename),
            delete: check_of(RiskTier::Delete, policy.delete),
        },
    });
    let listed = |p: Option<Policy>| p == Some(Policy::Auto);
    let delete_listed = matches!(policy.delete, Some(Policy::Auto | Policy::Ask));
    for tool in tools::all(&files) {
        let shown = match tool.which() {
            tools::Which::Delete => delete_listed,
            _ => listed(match tool.which() {
                tools::Which::List => policy.list,
                tools::Which::Create => policy.create,
                _ => policy.rename,
            }),
        };
        if shown {
            list.push(tool);
        }
    }
    routes::routes(files)
}

pub(crate) const BAD_FILE: &str =
    "a file id is 1 to 128 bytes without slashes, control or invisible formatting characters";

fn forbidden(tier: RiskTier, policy: Policy) -> Fail {
    Fail::from(Reply::failure(&Failure::Refused(Refusal::Forbidden {
        tier,
        policy,
    })))
}

fn failed(e: FileFail) -> Fail {
    match e {
        FileFail::Call(f) => Fail::from(Reply::failure(&f)),
        FileFail::Store(e) => {
            let status = match e {
                FileError::Invalid(_) => StatusCode::BAD_REQUEST,
                FileError::NotFound => StatusCode::NOT_FOUND,
                FileError::Exists | FileError::Full => StatusCode::CONFLICT,
                FileError::Unavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
            };
            if let FileError::Unavailable(why) = &e {
                eprintln!("meldframe-http: files: {why}");
            }
            Fail::new(status, e.code(), &e.to_string(), e.retryable())
        }
    }
}

impl Files {
    pub(crate) fn shared(&self) -> &Arc<Shared> {
        &self.shared
    }

    /// The caller may use the tool: only `Auto` lets a call run.
    fn allowed(check: &Check, who: &Principal, tier: RiskTier) -> Result<(), Fail> {
        match check(who) {
            Policy::Auto => Ok(()),
            policy => Err(forbidden(tier, policy)),
        }
    }

    async fn run<T: Send + 'static>(
        &self,
        who: &Principal,
        job: impl FnOnce() -> Result<T, FileFail> + Send + 'static,
    ) -> Result<T, Fail> {
        self.shared.blocking(who, job).await?.map_err(failed)
    }

    /// `limit` and `after` of a listing, as text from a query or a number from a tool.
    pub(crate) async fn list(
        &self,
        who: &Principal,
        limit: Option<usize>,
        after: Option<&str>,
    ) -> Result<Value, Fail> {
        Self::allowed(&self.checks.list, who, RiskTier::Read)?;
        if limit.is_some_and(|n| !(1..=MAX_PAGE).contains(&n)) {
            return Err(Fail::invalid(&format!("limit is 1 to {MAX_PAGE}")));
        }
        let cursor = after
            .map(Cursor::parse)
            .transpose()
            .map_err(|e| failed(e.into()))?;
        let (ops, w) = (self.ops.clone(), who.clone());
        let n = page_limit(limit);
        let page = self
            .run(who, move || ops.list(&w, n, cursor.as_ref()))
            .await?;
        let mut body = json!({"files": page.items.iter().map(entry).collect::<Vec<_>>()});
        if let Some(next) = page.next {
            body["next"] = json!(next.encode());
        }
        Ok(body)
    }

    pub(crate) async fn create(
        &self,
        who: &Principal,
        file: Option<String>,
        title: Option<String>,
    ) -> Result<Value, Fail> {
        Self::allowed(&self.checks.create, who, RiskTier::Change)?;
        let file = file.unwrap_or_else(new_id);
        if !valid_file(&file) {
            return Err(Fail::invalid(BAD_FILE));
        }
        let title = title
            .as_deref()
            .map(Title::parse)
            .transpose()
            .map_err(|e| failed(e.into()))?;
        let (ops, w) = (self.ops.clone(), who.clone());
        let made = self
            .run(who, move || ops.create(&w, &file, title.as_ref()))
            .await?;
        Ok(json!({"file": entry(&made)}))
    }

    pub(crate) async fn rename(
        &self,
        who: &Principal,
        file: String,
        title: Option<String>,
    ) -> Result<Value, Fail> {
        Self::allowed(&self.checks.rename, who, RiskTier::Change)?;
        if !valid_file(&file) {
            return Err(Fail::invalid(BAD_FILE));
        }
        let title = title
            .as_deref()
            .map(Title::parse)
            .transpose()
            .map_err(|e| failed(e.into()))?;
        let (ops, w) = (self.ops.clone(), who.clone());
        let named = self
            .run(who, move || ops.rename(&w, &file, title.as_ref()))
            .await?;
        Ok(json!({"file": entry(&named)}))
    }

    pub(crate) async fn delete(&self, who: &Principal, file: String) -> Result<Value, Fail> {
        if !valid_file(&file) {
            return Err(Fail::invalid(BAD_FILE));
        }
        // The policy comes before the store: a caller who may not delete learns nothing of which files exist.
        let policy = (self.checks.delete)(who);
        if policy == Policy::Deny {
            return Err(forbidden(RiskTier::Delete, policy));
        }
        let (ops, w, name) = (self.ops.clone(), who.clone(), file.clone());
        let gone = self.run(who, move || ops.delete(&w, &name, policy)).await?;
        // Wake the sockets of the file, so they read the `fileDeleted` frame the server queued without waiting for their timer.
        if let Some(wake) = self.shared.on_write.get() {
            wake(who, &file);
        }
        Ok(json!({"id": file, "ops": gone.ops, "bytes": gone.bytes}))
    }
}
