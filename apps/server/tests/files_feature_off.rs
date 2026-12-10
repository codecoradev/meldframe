//! ADR-0029: the limit of 500 files belongs to the cargo feature `files`. A build without it has no way to delete a file, so it
//! does not keep a limit that nothing could free: a first op on a new file is accepted at any count. Runs only in such a build
//! (`cargo test -p meldframe-server --no-default-features`).
#![cfg(not(feature = "files"))]

use files_store::MAX_FILES_PER_WORKSPACE;
use meldframe_host::{Op, Principal};
use meldframe_module::{Module, Registrar, RiskTier};
use meldframe_protocol::Command;
use meldframe_server::Server;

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

#[test]
fn a_first_op_is_accepted_at_any_file_count_when_the_list_is_not_built() {
    let mut s = Server::assemble_with(vec![Box::new(Painter)]);
    let index = s.file_index();
    for i in 0..MAX_FILES_PER_WORKSPACE {
        index
            .create("ws_1", &format!("f{i:03}"), None, 1)
            .unwrap_or_else(|e| panic!("file {i}: {e}"));
    }
    let who = Principal::new("ws_1", "agent:a");
    let done = s.submit_tool("paint", "one-more", &who, vec![add("k", "n")]);
    assert!(done.is_ok(), "{done:?}");
    assert!(
        index.get("ws_1", "one-more").unwrap().is_some(),
        "the 501st file is made by its first op"
    );
}
