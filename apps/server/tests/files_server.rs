//! ADR-0029, the calls of the server's file list without a transport: a create and a rename count in the workspace's minute
//! like an op, and a delete whose store call fails gives the person's approval back instead of burning it.

use files_store::{Cursor, FileEntry, FileError, FileIndex, Page, Removed, Title};
use meldframe_module::Policy;
use meldframe_principal::Principal;
use meldframe_server::{FileCallError, Server, SubmitError};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

fn agent() -> Principal {
    Principal::new("ws_1", "agent:a")
}

static NOW: AtomicU64 = AtomicU64::new(600_000);
fn clock() -> u64 {
    NOW.load(Ordering::SeqCst)
}

fn rate_code(r: Result<FileEntry, FileCallError>) -> &'static str {
    match r {
        Ok(_) => "ok",
        Err(e) => e.code(),
    }
}

#[test]
fn a_create_and_a_rename_count_in_the_workspaces_minute_like_an_op() {
    let mut s = Server::assemble().with_quotas(3, 1 << 30, clock);
    let me = agent();
    let t = Title::parse("T").unwrap();
    assert_eq!(rate_code(s.create_file(&me, "a", None)), "ok");
    assert_eq!(rate_code(s.rename_file(&me, "a", Some(&t))), "ok");
    assert_eq!(rate_code(s.create_file(&me, "b", None)), "ok");
    // The fourth call of the minute is the rate, whichever it is; nothing was made or renamed by it.
    assert_eq!(
        rate_code(s.create_file(&me, "c", None)),
        "quota_ops_per_minute"
    );
    assert_eq!(
        rate_code(s.rename_file(&me, "a", None)),
        "quota_ops_per_minute"
    );
    let index = s.file_index();
    assert!(index.get("ws_1", "c").unwrap().is_none());
    assert_eq!(
        index.get("ws_1", "a").unwrap().unwrap().title.as_deref(),
        Some("T")
    );
    // Another workspace has its own minute; a delete frees and is not counted; the next minute starts again.
    assert_eq!(
        rate_code(s.create_file(&Principal::new("ws_2", "agent:a"), "a", None)),
        "ok"
    );
    assert!(
        s.delete_file(&me, "b", Policy::Auto).is_ok(),
        "a delete is not counted"
    );
    NOW.store(660_000, Ordering::SeqCst);
    assert_eq!(rate_code(s.create_file(&me, "c", None)), "ok");
    // The refusals are in the call log under the tool that was asked.
    let refused: Vec<_> = s
        .calls(50)
        .into_iter()
        .filter(|c| c.outcome == "quota_ops_per_minute")
        .map(|c| c.tool)
        .collect();
    assert_eq!(refused, ["create_file", "rename_file"]);
}

/// An index that is the server's own, except that a delete fails while `down` is set.
#[derive(Debug)]
struct Flaky {
    inner: Arc<dyn FileIndex>,
    down: Arc<AtomicBool>,
}

impl FileIndex for Flaky {
    fn list(&self, w: &str, limit: usize, after: Option<&Cursor>) -> Result<Page, FileError> {
        self.inner.list(w, limit, after)
    }
    fn get(&self, w: &str, f: &str) -> Result<Option<FileEntry>, FileError> {
        self.inner.get(w, f)
    }
    fn create(
        &self,
        w: &str,
        f: &str,
        title: Option<&Title>,
        at_ms: u64,
    ) -> Result<FileEntry, FileError> {
        self.inner.create(w, f, title, at_ms)
    }
    fn admits(&self, w: &str, f: &str) -> Result<(), FileError> {
        self.inner.admits(w, f)
    }
    fn rename(&self, w: &str, f: &str, title: Option<&Title>) -> Result<FileEntry, FileError> {
        self.inner.rename(w, f, title)
    }
    fn delete(&self, w: &str, f: &str) -> Result<Removed, FileError> {
        if self.down.load(Ordering::SeqCst) {
            return Err(FileError::Unavailable("the database is down".into()));
        }
        self.inner.delete(w, f)
    }
}

#[test]
fn a_delete_the_store_fails_does_not_burn_the_approval_it_was_given() {
    let server = Server::assemble();
    let down = Arc::new(AtomicBool::new(false));
    let flaky = Flaky {
        inner: server.file_index(),
        down: down.clone(),
    };
    let mut s = server.with_file_index(Arc::new(flaky));
    let (me, owner) = (agent(), Principal::person("ws_1", "user:bea"));
    s.create_file(&me, "f", None).unwrap();
    let id = match s.delete_file(&me, "f", Policy::Ask) {
        Err(FileCallError::Submit(SubmitError::Approval(
            meldframe_host::approvals::ApprovalRefusal::Required { id },
        ))) => id,
        other => panic!("expected approval_required, got {other:?}"),
    };
    s.decide_approval(owner.as_person().unwrap(), &id, true)
        .unwrap();
    // The answer is there, the database is down: the delete fails, the file stays, and the answer is still good.
    down.store(true, Ordering::SeqCst);
    match s.delete_file(&me, "f", Policy::Ask) {
        Err(FileCallError::File(FileError::Unavailable(_))) => {}
        other => panic!("expected unavailable, got {other:?}"),
    }
    assert!(s.file_index().get("ws_1", "f").unwrap().is_some());
    down.store(false, Ordering::SeqCst);
    assert!(
        s.delete_file(&me, "f", Policy::Ask).is_ok(),
        "the same call goes through on the approval that was given once"
    );
    assert!(s.file_index().get("ws_1", "f").unwrap().is_none());
    // That was the one use: the next delete of a file of that name asks again.
    s.create_file(&me, "f", None).unwrap();
    assert!(matches!(
        s.delete_file(&me, "f", Policy::Ask),
        Err(FileCallError::Submit(SubmitError::Approval(
            meldframe_host::approvals::ApprovalRefusal::Required { .. }
        )))
    ));
}
