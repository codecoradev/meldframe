//! A scripted server for the parity tests of the Activity tab (E8.3.12): it reads the effects the shell kept in its outbox (what a
//! network half would send) and answers them as the routes do, so a revert, a restore, a review and a checkpoint go through their
//! whole round trip in the editor root's window with the real app layer. It is made up: no socket, no Postgres, no MCP; what a
//! test asserts of it is what the app layer and the panel do with an answer, never that the real server answers so.

use super::design::{Rt, act, action, header};
use meldframe_app::{Action, Effect};
use meldframe_protocol::Node;
use serde_json::{Value, json};
use std::collections::HashMap;

pub struct Server {
    seen: usize,
    /// The checkpoint rows the server holds, oldest first.
    pub rows: Vec<Value>,
    /// The batch headers the server holds, by number.
    pub headers: Vec<Value>,
    /// The file as the server keeps it at checkpoint `n`: a row made by a post keeps the file the window held when it posted it, and a
    /// test sets the file of a row it added itself.
    pub files: HashMap<u32, Vec<Node>>,
    /// Hold the answer of a post (a slow server): the key and the row of each held post, in order.
    pub hold_posts: bool,
    pub held: Vec<(String, Value)>,
    /// Answer a post with this refusal code.
    pub fail_posts: Option<&'static str>,
    /// Every effect asked of the transport so far, by the first word of its `Debug`.
    pub asked: Vec<String>,
    /// The actor that made each row and review (the person at this window).
    pub person: &'static str,
    /// The number of the last change the server made: an op of an agent and the confirmation of the person's own take the next one.
    pub seq: u64,
}

impl Server {
    pub fn new() -> Server {
        Server {
            seen: 0,
            rows: Vec::new(),
            headers: Vec::new(),
            files: HashMap::new(),
            hold_posts: false,
            held: Vec::new(),
            fail_posts: None,
            asked: Vec::new(),
            person: "user:desktop",
            seq: 0,
        }
    }

    pub fn count(&self, name: &str) -> usize {
        self.asked.iter().filter(|a| a.as_str() == name).count()
    }

    /// A manual row at change `seq`, as the server would hold it.
    pub fn add_row(
        &mut self,
        kind: &str,
        label: Option<&str>,
        about: Option<&str>,
        seq: u64,
    ) -> u32 {
        let n = self.rows.len() as u32 + 1;
        let by = (kind != "runStart").then_some(self.person);
        self.rows.push(
            json!({"n": n, "seq": seq, "kind": kind, "label": label, "about": about, "by": by,
            "atMs": 1_700_000_000_000u64 + u64::from(n)}),
        );
        n
    }

    /// Add a batch header as the server holds it.
    pub fn add_batch(&mut self, n: u32, actor: &str, prefix: &str, note: Option<&str>) {
        self.headers.push(header(n, actor, prefix, note));
    }

    pub fn unreviewed(&self) -> u64 {
        self.headers
            .iter()
            .filter(|h| h["review"] != "accepted")
            .count() as u64
    }

    /// The list of checkpoints as the route answers it.
    pub fn checkpoints_action(&self, can_create: bool) -> Action {
        let mut rows = self.rows.clone();
        rows.reverse();
        action(json!({"type": "checkpointsLoaded", "checkpoints": rows, "canCreate": can_create}))
    }

    /// The page of batches as the route answers it (newest first).
    pub fn batches_action(&self, can_review: bool) -> Action {
        let mut headers = self.headers.clone();
        headers.reverse();
        action(
            json!({"type": "batchesLoaded", "page": {"batches": headers, "hasMore": false,
            "unreviewedCount": self.unreviewed(), "canReview": can_review}}),
        )
    }

    /// Answer what the app asked since the last call, and what those answers ask in turn, until it asks nothing more.
    pub fn serve(&mut self, rt: &mut Rt) {
        for _ in 0..8 {
            let fresh: Vec<Effect> = rt.state.outbox()[self.seen..].to_vec();
            self.seen += fresh.len();
            if fresh.is_empty() {
                return;
            }
            let nodes = rt.state.app().base().to_vec();
            let mut answers = Vec::new();
            for effect in fresh {
                self.asked.push(
                    format!("{effect:?}")
                        .split([' ', '{'])
                        .next()
                        .unwrap_or_default()
                        .to_owned(),
                );
                answers.extend(self.answer(&effect, &nodes));
            }
            act(rt, answers);
        }
        panic!("the scripted server and the app keep asking each other");
    }

    /// Release the posts held, in order, as the server answers a slow request.
    pub fn release(&mut self, rt: &mut Rt) {
        self.hold_posts = false;
        let held = std::mem::take(&mut self.held);
        let answers = held.into_iter().map(|(k, r)| post_answer(&k, r)).collect();
        act(rt, answers);
        self.serve(rt);
    }

    fn answer(&mut self, effect: &Effect, nodes: &[Node]) -> Vec<Action> {
        match effect {
            Effect::FetchCheckpoints {} => vec![self.checkpoints_action(true)],
            Effect::FetchBatches { .. } => vec![self.batches_action(true)],
            Effect::PostCheckpoint {
                key,
                kind,
                label,
                about,
                seq,
            } => {
                if let Some(code) = self.fail_posts {
                    return vec![action(json!({"type": "checkpointRequestFailed",
                        "request": {"type": "post", "key": key}, "code": code}))];
                }
                let kind = serde_json::to_value(kind).expect("a kind");
                let n = self.add_row(
                    kind.as_str().expect("a word"),
                    label.as_deref(),
                    about.as_deref(),
                    *seq,
                );
                // The file the server keeps at this row is the file the window holds when it asks for it.
                self.files.insert(n, nodes.to_vec());
                let row = self.rows.last().cloned().expect("the row just made");
                if self.hold_posts {
                    self.held.push((key.clone(), row));
                    return Vec::new();
                }
                vec![post_answer(key, row)]
            }
            Effect::FetchCheckpointState { n } => {
                let row = self
                    .rows
                    .iter()
                    .find(|r| r["n"] == *n)
                    .expect("a known row");
                let nodes = self.files.get(n).cloned().expect("the file at that row");
                vec![action(
                    json!({"type": "checkpointStateLoaded", "n": n, "seq": row["seq"],
                    "nodes": nodes}),
                )]
            }
            Effect::PutBatchReview { n, state } => {
                let who = self.person;
                let state = match format!("{state:?}").as_str() {
                    "Unreviewed" => "unreviewed",
                    "Accepted" => "accepted",
                    "NeedsReview" => "needs_review",
                    other => panic!("a review state the script does not know: {other}"),
                };
                let h = self
                    .headers
                    .iter_mut()
                    .find(|h| h["n"] == *n)
                    .expect("a known batch");
                let rev = h["rev"].as_u64().unwrap_or(0) + 100;
                h["rev"] = json!(rev);
                h["review"] = json!(state);
                h["reviewedBy"] = json!(who);
                h["reviewedAtMs"] = json!(1_700_000_100_000u64);
                let header = h.clone();
                // The route answers with the row; the live socket then carries the batch frame with the count.
                vec![
                    action(json!({"type": "batchReviewed", "batch": header})),
                    action(json!({"type": "frame", "nowMs": 1_700_000_100_000u64,
                        "frame": {"type": "batch", "header": header, "unreviewedCount": self.unreviewed()}})),
                ]
            }
            Effect::SendOps { ops } => ops
                .iter()
                .map(|o| {
                    self.seq += 1;
                    remote(
                        self.seq,
                        self.person,
                        &o.key,
                        serde_json::to_value(&o.command).expect("a command"),
                    )
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The ops of one batch of `actor` arrive as the live socket brings them (keys `prefix:0`, `prefix:1`, ...), and then its header,
    /// which the server wrote with the note and the count of what it wrote.
    pub fn batch(
        &mut self,
        rt: &mut Rt,
        n: u32,
        actor: &str,
        prefix: &str,
        note: Option<&str>,
        commands: Vec<Value>,
    ) {
        let first = self.seq + 1;
        let written = commands.len();
        let mut frames = Vec::new();
        for (i, command) in commands.into_iter().enumerate() {
            self.seq += 1;
            frames.push(remote(self.seq, actor, &format!("{prefix}:{i}"), command));
        }
        let mut h = header(n, actor, prefix, note);
        h["commands"] = json!(written);
        h["written"] = json!(written);
        h["firstSeq"] = json!(first);
        h["lastSeq"] = json!(self.seq);
        self.headers.push(h.clone());
        frames.push(action(
            json!({"type": "frame", "nowMs": 1_700_000_000_000u64,
            "frame": {"type": "batch", "header": h, "unreviewedCount": self.unreviewed()}}),
        ));
        act(rt, frames);
        self.serve(rt);
    }
}

/// The answer to a post: the row the server made for the request with `key`.
fn post_answer(key: &str, row: Value) -> Action {
    action(json!({"type": "checkpointPosted", "key": key, "checkpoint": row}))
}

/// An op of `actor` with batch key `key` (`prefix:index`), as the live socket brings it: `command` is the JSON of the command.
pub fn remote(seq: u64, actor: &str, key: &str, command: Value) -> Action {
    action(
        json!({"type": "frame", "nowMs": 1_700_000_000_000u64, "frame": {"type": "event", "seq": seq,
        "actor": actor, "key": key, "command": command}}),
    )
}
