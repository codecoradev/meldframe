//! ADR-0029: the file list on the two backings. A delete takes everything kept for the file (its ops and snapshots, batch
//! headers, checkpoints and critique list) and nothing of another file or of another workspace's file of the same name; the
//! storage the server counts is what a restarted server reads from the database; titles and the list survive a restart.
//! Postgres runs skip without `DATABASE_URL` (`MELDFRAME_REQUIRE_PG=1` makes that a failure); memory always runs.

#[path = "rooms_common/mod.rs"]
mod common;

use activity_store::checkpoints::CheckpointStore;
use files_store::Title;
use meldframe_activity::NewBatch;
use meldframe_activity::checkpoints::{Kind, Label, NewCheckpoint};
use meldframe_host::{Op, Principal, Store};
use meldframe_module::{Module, Policy, Registrar, RiskTier};
use meldframe_protocol::Command;
use meldframe_server::{Backing, Server, room_key};

struct Painter;
impl Module for Painter {
    fn name(&self) -> &'static str {
        "painter"
    }
    fn register(&self, r: &mut Registrar) {
        r.agent_tool("paint", "Paint a node.", RiskTier::Change);
    }
}

fn add(key: &str, id: &str) -> Op {
    let node = serde_json::from_value(serde_json::json!({"id": id, "type": "frame"})).unwrap();
    Op::new(key, Command::AddNode { node, index: None })
}

fn batch(key: &str) -> NewBatch {
    NewBatch {
        actor: "agent:test".into(),
        key_prefix: key.into(),
        tool: "paint".into(),
        commands: 1,
        written: 1,
        known: None,
        atomic: false,
        first_seq: 1,
        last_seq: 1,
        at_ms: 5,
        note: None,
    }
}

fn manual(by: &str) -> NewCheckpoint {
    NewCheckpoint::by_person(Kind::Manual, 1, Label::parse("before").unwrap(), None, by).unwrap()
}

fn boot(backing: &Backing) -> Server {
    Server::assemble_in(vec![Box::new(Painter)], backing.clone())
}

fn paint(s: &mut Server, ws: &str, file: &str, n: usize) {
    let who = Principal::new(ws, "agent:test");
    for i in 0..n {
        s.submit_tool(
            "paint",
            file,
            &who,
            vec![add(&format!("k{i}"), &format!("n{i}"))],
        )
        .unwrap();
    }
}

/// Everything the three stores beside the log keep for `file`, as a count of rows.
struct Beside {
    batches: std::sync::Arc<dyn activity_store::activity::BatchStore>,
    checkpoints: std::sync::Arc<dyn CheckpointStore>,
    reviews: std::sync::Arc<dyn design_review::ReviewStore>,
}

impl Beside {
    fn of(backing: &Backing) -> Beside {
        Beside {
            batches: backing.batches(),
            checkpoints: backing.checkpoints(),
            reviews: backing.reviews(),
        }
    }

    fn fill(&self, ws: &str, file: &str) {
        self.batches.record(ws, file, &batch("b")).unwrap();
        self.checkpoints
            .create(ws, file, Some("c1"), &manual("person:ana"), 10)
            .unwrap();
        self.reviews
            .add(ws, file, "agent:test", &["look at this".to_owned()])
            .unwrap();
    }

    fn rows(&self, ws: &str, file: &str) -> (usize, usize, usize) {
        let q = activity_store::activity::Query {
            before: None,
            after: None,
            limit: 50,
        };
        (
            self.batches.list(ws, file, &q).unwrap().headers.len(),
            self.checkpoints.list(ws, file).unwrap().len(),
            self.reviews.list(ws, file).unwrap().len(),
        )
    }
}

fn scenario(backing: &Backing, restart: &dyn Fn() -> Backing, counts_survive: bool) {
    let mut server = boot(backing);
    let beside = Beside::of(backing);
    for (ws, file, n) in [
        ("ws_1", "doomed", 3),
        ("ws_1", "kept", 2),
        ("ws_2", "doomed", 1),
    ] {
        paint(&mut server, ws, file, n);
        beside.fill(ws, file);
    }
    let me = Principal::new("ws_1", "user:ana");
    let title = Title::parse("The doomed one").unwrap();
    server.rename_file(&me, "doomed", Some(&title)).unwrap();
    let (before, _) = server.ops_storage("ws_1");

    let freed = server.delete_file(&me, "doomed", Policy::Auto).unwrap();
    assert_eq!(freed.ops, 3);
    // Its log is gone, and so is everything beside it; the other file and the other workspace's same name are whole.
    assert_eq!(
        backing
            .store()
            .latest_seq(&room_key("ws_1", "doomed"))
            .unwrap(),
        0
    );
    assert_eq!(beside.rows("ws_1", "doomed"), (0, 0, 0));
    assert_eq!(beside.rows("ws_1", "kept"), (1, 1, 1));
    assert_eq!(beside.rows("ws_2", "doomed"), (1, 1, 1));
    assert_eq!(
        backing
            .store()
            .latest_seq(&room_key("ws_2", "doomed"))
            .unwrap(),
        1
    );
    // The quota took the bytes back, and a server that reads them from the store gets the same number.
    let (after, _) = server.ops_storage("ws_1");
    assert_eq!(after, before - freed.bytes);
    let index = server.file_index();
    let page = index.list("ws_1", 50, None).unwrap();
    let listed: Vec<_> = page.items.iter().map(|f| (f.id.as_str(), f.seq)).collect();
    assert_eq!(listed, [("kept", 2)]);
    let calls: Vec<_> = server.calls(50).into_iter().map(|c| c.tool).collect();
    assert!(calls.iter().any(|t| t == "delete_file"), "{calls:?}");
    assert!(calls.iter().any(|t| t == "rename_file"), "{calls:?}");
    drop(server);

    // A restarted server reads the same list and titles, and with Postgres the same storage (memory starts its counts from zero); a name that was deleted stays gone.
    let again = restart();
    let mut second = boot(&again);
    let page = second.file_index().list("ws_1", 50, None).unwrap();
    assert_eq!(
        page.items.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(),
        ["kept"]
    );
    if counts_survive {
        assert_eq!(
            second.ops_storage("ws_1").0,
            after,
            "the counter and the store agree"
        );
    }
    let t = Title::parse("Kept, renamed").unwrap();
    second.rename_file(&me, "kept", Some(&t)).unwrap();
    assert_eq!(
        second
            .file_index()
            .get("ws_1", "kept")
            .unwrap()
            .unwrap()
            .title
            .as_deref(),
        Some("Kept, renamed")
    );
    let other = second.file_index().list("ws_2", 50, None).unwrap();
    assert_eq!(other.items.len(), 1, "{other:?}");
}

#[test]
fn memory_deletes_everything_kept_for_the_file_and_nothing_else() {
    let backing = Backing::memory();
    // Memory has no restart: the same backing stands for it, which is what the in-process server does.
    let again = backing.clone();
    scenario(&backing, &move || again.clone(), false);
}

#[test]
fn postgres_deletes_everything_kept_for_the_file_and_survives_a_restart() {
    let Some(db) = common::fresh() else {
        eprintln!("SKIPPED: DATABASE_URL is not set");
        return;
    };
    let backing = Backing::Postgres(db.store());
    scenario(&backing, &|| Backing::Postgres(db.reconnect()), true);
}

#[test]
fn postgres_makes_a_file_by_its_first_op_and_lists_it_after_a_restart() {
    let Some(db) = common::fresh() else {
        eprintln!("SKIPPED: DATABASE_URL is not set");
        return;
    };
    let mut first = boot(&Backing::Postgres(db.store()));
    paint(&mut first, "ws_1", "implicit", 2);
    let me = Principal::new("ws_1", "user:ana");
    first.create_file(&me, "explicit", None).unwrap();
    drop(first);
    let second = boot(&Backing::Postgres(db.reconnect()));
    let page = second.file_index().list("ws_1", 50, None).unwrap();
    let mut got: Vec<_> = page.items.iter().map(|f| (f.id.as_str(), f.seq)).collect();
    got.sort_unstable();
    assert_eq!(got, [("explicit", 0), ("implicit", 2)]);
}

#[test]
fn a_file_that_was_there_before_the_list_is_listed_with_its_ops() {
    // A database from before migration 0011 has file rows with ops and no title: the list needs no data migration.
    let Some(db) = common::fresh() else {
        eprintln!("SKIPPED: DATABASE_URL is not set");
        return;
    };
    let mut first = boot(&Backing::Postgres(db.store()));
    paint(&mut first, "ws_1", "old", 3);
    drop(first);
    let second = boot(&Backing::Postgres(db.reconnect()));
    let found = second.file_index().get("ws_1", "old").unwrap().unwrap();
    assert_eq!((found.seq, found.title), (3, None));
    assert!(found.updated_ms >= found.created_ms);
}
