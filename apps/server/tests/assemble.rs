//! The composition root proves omission at build level: the tool list follows the cargo features.
//! Run `cargo test -p meldframe-server --no-default-features` for the feature-off half.

use meldframe_host::{Op, Principal, Refusal};
use meldframe_module::{Policy, RiskTier};
use meldframe_protocol::Command;
use meldframe_server::{Server, SubmitError};

fn who() -> Principal {
    Principal::new("ws_dev", "agent:test")
}

fn add(key: &str) -> Op {
    let node = serde_json::from_value(serde_json::json!({"id": "n1", "type": "frame"})).unwrap();
    Op::new(key, Command::AddNode { node, index: None })
}

fn tool_names(server: &Server) -> Vec<&'static str> {
    server
        .registry()
        .agent_tools()
        .iter()
        .map(|t| t.name)
        .collect()
}

#[cfg(feature = "example")]
mod feature_on {
    use super::*;

    #[test]
    fn the_tool_list_has_example_ping_with_its_tier() {
        let server = Server::assemble();
        assert!(tool_names(&server).contains(&"example_ping"));
        let mut expected = vec!["example"];
        expected.extend(["mcp"].into_iter().filter(|_| cfg!(feature = "mcp")));
        expected.extend(
            ["capture"]
                .into_iter()
                .filter(|_| cfg!(feature = "capture")),
        );
        expected.extend(["assets"].into_iter().filter(|_| cfg!(feature = "assets")));
        let review = cfg!(feature = "design-review");
        expected.extend(["design-review"].into_iter().filter(|_| review));
        expected.extend(["export"].into_iter().filter(|_| cfg!(feature = "export")));
        let import = cfg!(feature = "variables-import");
        expected.extend(["variables-import"].into_iter().filter(|_| import));
        let html = cfg!(feature = "html-import");
        expected.extend(["html-import"].into_iter().filter(|_| html));
        expected.extend(
            ["variant"]
                .into_iter()
                .filter(|_| cfg!(feature = "variant")),
        );
        let activity = ["activity"]
            .into_iter()
            .filter(|_| cfg!(feature = "activity"));
        expected.extend(activity);
        let checkpoints = ["checkpoints"]
            .into_iter()
            .filter(|_| cfg!(feature = "checkpoints"));
        expected.extend(checkpoints);
        expected.extend(["files"].into_iter().filter(|_| cfg!(feature = "files")));
        assert_eq!(server.registry().module_names(), expected);
        let tool = server.registry().agent_tool("example_ping").unwrap();
        assert_eq!(tool.tier, RiskTier::Read);
    }

    #[test]
    fn a_read_tool_cannot_submit_an_op_that_changes_data() {
        // The tool's tier is an upper bound on the tier of what it submits.
        let mut server = Server::assemble();
        let err = server
            .submit_tool("example_ping", "file_dev", &who(), vec![add("k1")])
            .unwrap_err();
        assert!(
            matches!(
                err,
                SubmitError::Refused(Refusal::Forbidden {
                    tier: RiskTier::Change,
                    policy: Policy::Deny
                })
            ),
            "{err:?}"
        );
    }
}

#[cfg(not(feature = "example"))]
mod feature_off {
    use super::*;

    #[test]
    fn a_build_without_the_example_feature_does_not_list_its_tool() {
        let server = Server::assemble();
        assert!(!tool_names(&server).contains(&"example_ping"));
        assert!(!server.registry().module_names().contains(&"example"));
        assert!(server.registry().agent_tool("example_ping").is_none());
    }

    #[test]
    fn a_tool_that_was_left_out_is_denied_at_the_gate() {
        let mut server = Server::assemble();
        let err = server
            .submit_tool("example_ping", "file_dev", &who(), vec![add("k1")])
            .unwrap_err();
        assert!(matches!(
            err,
            SubmitError::Refused(Refusal::Forbidden {
                policy: Policy::Deny,
                ..
            })
        ));
    }
}

#[test]
fn an_unknown_tool_is_denied() {
    let mut server = Server::assemble();
    let err = server
        .submit_tool("no_such_tool", "file_dev", &who(), vec![add("k1")])
        .unwrap_err();
    assert!(
        matches!(
            err,
            SubmitError::Refused(Refusal::Forbidden {
                policy: Policy::Deny,
                ..
            })
        ),
        "{err:?}"
    );
}

/// The capture module is compiled in only with its feature, and its tool is a Read.
#[test]
fn the_capture_tool_is_listed_only_when_the_feature_is_on() {
    let server = Server::assemble();
    let tool = server.registry().agent_tool("capture");
    if cfg!(feature = "capture") {
        let tool = tool.expect("listed");
        assert_eq!((tool.module, tool.tier), ("capture", RiskTier::Read));
    } else {
        assert!(tool.is_none());
    }
}

/// The checkpoints module is compiled in only with its feature: its two calls are registered so a deployment can deny
/// them and the call log records their tier, and neither is an MCP tool.
#[test]
fn the_checkpoint_calls_are_registered_only_when_the_feature_is_on() {
    let server = Server::assemble();
    let create = server.registry().agent_tool("checkpoint_create");
    let state = server.registry().agent_tool("checkpoint_state");
    if cfg!(feature = "checkpoints") {
        let (create, state) = (create.expect("listed"), state.expect("listed"));
        assert_eq!(
            (create.module, create.tier),
            ("checkpoints", RiskTier::Change)
        );
        assert_eq!((state.module, state.tier), ("checkpoints", RiskTier::Read));
    } else {
        assert!(create.is_none() && state.is_none());
    }
}

/// The files module is compiled in only with its feature: its four tools are registered at their tiers, and a build
/// without it has none of them, so the gate denies them.
#[test]
fn the_file_tools_are_listed_only_when_the_feature_is_on() {
    let server = Server::assemble();
    let wanted = [
        ("list_files", RiskTier::Read),
        ("create_file", RiskTier::Change),
        ("rename_file", RiskTier::Change),
        ("delete_file", RiskTier::Delete),
    ];
    for (name, tier) in wanted {
        let tool = server.registry().agent_tool(name);
        if cfg!(feature = "files") {
            let tool = tool.expect("listed");
            assert_eq!((tool.module, tool.tier), ("files", tier), "{name}");
        } else {
            assert!(tool.is_none(), "{name}");
        }
    }
}

/// The HTML import module is compiled in only with its feature (`html-import`), and its tool is a Change: a build
/// without the feature has no `import_html` in its registry, so the gate denies it.
#[test]
fn the_import_html_tool_is_listed_only_when_the_feature_is_on() {
    let server = Server::assemble();
    let tool = server.registry().agent_tool("import_html");
    if cfg!(feature = "html-import") {
        let tool = tool.expect("listed");
        assert_eq!((tool.module, tool.tier), ("html-import", RiskTier::Change));
    } else {
        assert!(tool.is_none());
        let mut server = Server::assemble();
        let err = server
            .submit_tool("import_html", "file_dev", &who(), vec![add("k1")])
            .unwrap_err();
        assert!(matches!(
            err,
            SubmitError::Refused(Refusal::Forbidden {
                policy: Policy::Deny,
                ..
            })
        ));
    }
}
