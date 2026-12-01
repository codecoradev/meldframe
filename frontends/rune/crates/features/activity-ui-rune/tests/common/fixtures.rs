//! The data of the tests: lanes, batch rows and checkpoints as the app layer gives them, written as the JSON of the model.

use super::value;
use meldframe_app_model::{ActivityState, Checkpoint, CheckpointsStatus};
use serde_json::{Value, json};

/// 2023-11-14 22:13:20 UTC, in milliseconds.
pub const T: u64 = 1_700_000_000_000;

pub struct Data {
    pub activity: ActivityState,
    pub checkpoints: Vec<Checkpoint>,
    pub can_create: bool,
    pub status: CheckpointsStatus,
}

/// The actor view the app layer gives for `actor`: its kind, name and tone.
pub fn view(actor: &str, name: &str, kind: &str, tone: &str) -> Value {
    json!({"actor": actor, "kind": kind, "name": name, "tone": tone})
}

pub fn lane(
    actor: &str,
    name: &str,
    kind: &str,
    tone: &str,
    state: &str,
    ops: u32,
    batches: &[&str],
) -> Value {
    json!({
        "actor": actor, "view": view(actor, name, kind, tone), "state": state, "ops": ops, "lastAtMs": T,
        "runs": [{"startMs": T - 600_000, "endMs": T, "ops": ops}], "batches": batches,
    })
}

/// A batch row with every field the model has; `over` replaces fields.
pub fn row(actor: &str, prefix: &str, n: Option<u32>, over: Value) -> Value {
    let mut r = json!({
        "actor": actor, "keyPrefix": prefix, "n": n, "rev": 1, "firstSeq": 1, "lastSeq": 4, "commands": 4, "written": 4,
        "atomic": false, "atMs": T, "note": null, "status": "applied", "review": "unreviewed", "reviewedBy": null,
        "reviewedAtMs": null, "summary": {"added": 2, "changed": 1, "removed": 0, "names": ["Hero", "Title"]},
        "canShow": true, "revertable": true, "inEffect": null,
    });
    for (k, v) in over.as_object().expect("an object") {
        r[k] = v.clone();
    }
    r
}

pub fn activity(lanes: Vec<Value>, rows: Vec<Value>, over: Value) -> ActivityState {
    let mut a = json!({
        "unreviewedCount": 0, "canReview": false, "lanes": lanes, "rows": rows, "selected": null, "hasOlder": false, "touches": [],
    });
    for (k, v) in over.as_object().expect("an object") {
        a[k] = v.clone();
    }
    value(a)
}

pub fn checkpoint(id: &str, n: u32, seq: u64, kind: &str, over: Value) -> Value {
    let mut c = json!({"id": id, "n": n, "seq": seq, "kind": kind, "atMs": T});
    for (k, v) in over.as_object().expect("an object") {
        c[k] = v.clone();
    }
    c
}

/// A file with work in it: the window's own lane (Ada), an agent that is working with three batches (one with a note, one partial,
/// one marked needs review) and another that is idle with a batch from before the page loaded; the person may review.
pub fn busy() -> Data {
    let claude = "agent:claude";
    let rows = vec![
        row(
            claude,
            "b3",
            Some(3),
            json!({"note": "Moved the hero into the grid.\nThe title follows it.", "review": "needs_review",
                   "reviewedBy": "person:ada", "reviewedAtMs": T - 30_000}),
        ),
        row(
            claude,
            "b2",
            Some(2),
            json!({"status": "partial", "commands": 30, "written": 18, "atomic": false,
                   "summary": {"added": 0, "changed": 5, "removed": 1, "names": ["Card"]}, "inEffect": false, "revertable": true}),
        ),
        row(
            claude,
            "b1",
            Some(1),
            json!({"review": "accepted", "summary": null, "canShow": false, "revertable": false}),
        ),
        row(
            "agent:cursor",
            "b1",
            Some(7),
            json!({"revertable": false, "summary": {"added": 0, "changed": 0, "removed": 0, "names": []}}),
        ),
        row(
            OWN_ACTOR,
            "p1",
            Some(4),
            json!({"summary": {"added": 1, "changed": 0, "removed": 0, "names": ["Box"]}}),
        ),
    ];
    let lanes = vec![
        lane(
            claude,
            "claude",
            "agent",
            "agent1",
            "working",
            12,
            &["b3", "b2", "b1"],
        ),
        lane(
            "agent:cursor",
            "cursor",
            "agent",
            "agent2",
            "idle",
            3,
            &["b1"],
        ),
        lane(OWN_ACTOR, "ada", "person", "person", "quiet", 1, &["p1"]),
    ];
    Data {
        activity: activity(
            lanes,
            rows,
            json!({"unreviewedCount": 3, "canReview": true, "selected": {"actor": claude, "keyPrefix": "b2"}, "hasOlder": true}),
        ),
        checkpoints: vec![
            value(checkpoint(
                "cp3",
                3,
                41,
                "manual",
                json!({"label": "Before the review",
                "by": view(OWN_ACTOR, "ada", "person", "person")}),
            )),
            value(checkpoint(
                "cp2",
                2,
                30,
                "beforeRevert",
                json!({"about": view(claude, "claude", "agent", "agent1"),
                "by": view(OWN_ACTOR, "ada", "person", "person")}),
            )),
            value(checkpoint(
                "cp1",
                1,
                12,
                "runStart",
                json!({"about": view(claude, "claude", "agent", "agent1")}),
            )),
        ],
        can_create: true,
        status: CheckpointsStatus::Loaded,
    }
}

/// The actor of the window, as a string the fixtures share.
pub const OWN_ACTOR: &str = "person:ada";

/// Nothing yet: no lane, no row, no checkpoint, and the count not known.
pub fn empty_unknown() -> Data {
    Data {
        activity: activity(vec![], vec![], json!({"unreviewedCount": null})),
        checkpoints: vec![],
        can_create: false,
        status: CheckpointsStatus::Unread,
    }
}
