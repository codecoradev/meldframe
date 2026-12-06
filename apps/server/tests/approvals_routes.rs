//! ADR-0022, slice 17: the person's routes for approvals, end to end on the real server and a real socket. An agent
//! authenticated by bearer token asks to delete a frame and is told to wait; the person, by session cookie, lists what
//! waits and answers it; the agent's retry is admitted once or stays refused. What a caller who is not that person
//! gets, and what hostile paths and bodies get, is in `approvals_hostile.rs`.

mod approvals_world;
mod mcp_common;
mod principal_world;

use approvals_world::*;
use principal_world::Wiring;
use serde_json::json;
use std::time::Duration;

#[tokio::test]
async fn the_person_lists_what_waits_and_approves_and_the_retry_is_admitted_exactly_once() {
    let h = start().await;
    let id = ask(&h, "hero", "del-1").await;
    assert_eq!(nodes(&h), 3, "nothing was deleted while it waits");

    let listed = list(&h, BEA).await;
    assert_eq!(listed.status, 200, "{}", listed.body);
    assert_eq!(listed.body["total"], 1);
    let approval = &listed.body["approvals"][0];
    assert_eq!(approval["id"], json!(id));
    assert_eq!(approval["actor"], "agent:all");
    assert_eq!(approval["file"], "f");
    assert_eq!(approval["kind"], "remove_node");
    assert_eq!(approval["nodeId"], "hero");
    assert_eq!(approval["state"], "pending");
    let mut shown: Vec<_> = approval.as_object().unwrap().keys().cloned().collect();
    shown.sort();
    let want = [
        "actor",
        "createdAt",
        "expiresAt",
        "file",
        "id",
        "kind",
        "nodeId",
        "state",
    ];
    assert_eq!(shown, want, "the command and the key are not shown");
    assert_eq!(listed.headers["cache-control"], "no-store");

    let said = answer(&h, BEA, &id, "approve").await;
    assert_eq!(said.status, 200, "{}", said.body);
    assert_eq!(
        said.body,
        json!({"approval": {"id": id, "state": "approved"}})
    );
    assert_eq!(nodes(&h), 3, "an answer deletes nothing by itself");

    let retry = agent_delete(&h, "hero", "del-1").await;
    assert_eq!(retry["status"], 200, "{retry}");
    assert_eq!(retry["accepted"][0]["written"], true, "{retry}");
    assert_eq!(nodes(&h), 1, "the frame and its text are gone");
    let again = agent_delete(&h, "hero", "del-1").await;
    assert_ne!(
        again["accepted"][0]["written"], true,
        "written twice: {again}"
    );
    assert_eq!(nodes(&h), 1);

    let all = h.spy.server.calls(100);
    let entry = all
        .iter()
        .find(|c| c.tool == "decide_approval")
        .expect("logged");
    assert_eq!(
        (entry.actor.as_str(), entry.file.as_str()),
        ("user:bea", "f")
    );
    assert_eq!(
        all.iter().filter(|c| c.tool == "decide_approval").count(),
        1
    );
    assert!(
        list(&h, BEA).await.body["approvals"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_second_person_of_the_workspace_sees_and_answers_the_same_approvals() {
    let h = start().await;
    let id = ask(&h, "hero", "del-1").await;
    assert_eq!(ids(&list(&h, DEE).await), std::slice::from_ref(&id));
    let said = answer(&h, DEE, &id, "approve").await;
    assert_eq!(said.status, 200, "{}", said.body);
    let entry = h.spy.server.calls(100);
    let entry = entry.iter().find(|c| c.tool == "decide_approval").unwrap();
    assert_eq!(entry.actor, "user:dee", "the entry names who answered");
}

#[tokio::test]
async fn a_denied_approval_keeps_the_delete_refused() {
    let h = start().await;
    let id = ask(&h, "hero", "del-1").await;
    let said = answer(&h, BEA, &id, "deny").await;
    assert_eq!(said.status, 200, "{}", said.body);
    assert_eq!(said.body["approval"]["state"], "denied");
    let retry = agent_delete(&h, "hero", "del-1").await;
    assert_eq!(retry["status"], 403, "{retry}");
    assert_eq!(retry["error"]["code"], "approval_denied", "{retry}");
    assert_eq!(nodes(&h), 3, "a denied delete is not written");
    assert!(
        ids(&list(&h, BEA).await).is_empty(),
        "a denied request waits for nobody"
    );
    let late = answer(&h, BEA, &id, "approve").await;
    assert_eq!(
        (late.status, late.code()),
        (409, "approval_not_pending"),
        "{}",
        late.body
    );
    assert_eq!(late.body["error"]["state"], "denied");
}

#[tokio::test]
async fn a_second_answer_to_the_same_request_is_refused_whatever_it_says() {
    let h = start().await;
    let id = ask(&h, "hero", "del-1").await;
    assert_eq!(answer(&h, BEA, &id, "approve").await.status, 200);
    for (sid, word) in [
        (BEA, "approve"),
        (BEA, "deny"),
        (DEE, "approve"),
        (DEE, "deny"),
    ] {
        let again = answer(&h, sid, &id, word).await;
        assert_eq!(
            (again.status, again.code()),
            (409, "approval_not_pending"),
            "{}",
            again.body
        );
        assert_eq!(again.body["error"]["state"], "approved");
    }
    // The refusals changed nothing: the approval still lets the retry through, once.
    let retry = agent_delete(&h, "hero", "del-1").await;
    assert_eq!(retry["status"], 200, "{retry}");
}

#[tokio::test]
async fn an_approval_that_was_used_lets_nothing_else_through() {
    let h = start().await;
    let id = ask(&h, "hero", "del-1").await;
    assert_eq!(answer(&h, BEA, &id, "approve").await.status, 200);
    assert_eq!(agent_delete(&h, "hero", "del-1").await["status"], 200);
    // The answer was spent on that call: another frame needs its own, and the old id takes no answer any more.
    let next = ask(&h, "side", "del-2").await;
    assert_ne!(next, id);
    let old = answer(&h, BEA, &id, "approve").await;
    assert_eq!(
        (old.status, old.code()),
        (409, "approval_not_pending"),
        "{}",
        old.body
    );
    assert_eq!(old.body["error"]["state"], "consumed");
    assert_eq!(nodes(&h), 1, "the second frame is still there");
    assert_eq!(ids(&list(&h, BEA).await), [next]);
}

#[tokio::test]
async fn an_approval_that_ran_out_is_not_listed_and_takes_no_answer() {
    let h = started(Wiring {
        approval_ttl_ms: Some(400),
        ..approvals_world::wiring(page_config())
    })
    .await;
    let id = ask(&h, "hero", "del-1").await;
    assert_eq!(ids(&list(&h, BEA).await), std::slice::from_ref(&id));
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(
        ids(&list(&h, BEA).await).is_empty(),
        "offered an answer that would be refused"
    );
    let late = answer(&h, BEA, &id, "approve").await;
    assert_eq!(
        (late.status, late.code()),
        (409, "approval_not_pending"),
        "{}",
        late.body
    );
    assert_eq!(late.body["error"]["state"], "expired");
    let retry = agent_delete(&h, "hero", "del-1").await;
    assert_eq!(retry["error"]["code"], "approval_expired", "{retry}");
    assert_eq!(nodes(&h), 3);
}

#[tokio::test]
async fn an_approval_given_in_time_runs_out_unused_too() {
    let h = started(Wiring {
        approval_ttl_ms: Some(500),
        ..approvals_world::wiring(page_config())
    })
    .await;
    let id = ask(&h, "hero", "del-1").await;
    assert_eq!(answer(&h, BEA, &id, "approve").await.status, 200);
    tokio::time::sleep(Duration::from_millis(700)).await;
    let retry = agent_delete(&h, "hero", "del-1").await;
    let code = &retry["error"]["code"];
    assert_eq!(
        code, "approval_expired",
        "an approval that went stale let a delete through: {retry}"
    );
    assert_eq!(nodes(&h), 3);
}

#[tokio::test]
async fn the_end_of_a_grant_denies_what_its_agent_waits_for_and_nothing_else() {
    let h = start().await;
    let mine = ask(&h, "hero", "del-1").await;
    let other = ask(&h, "side", "del-2").await;
    // The grants slice calls this when a grant ends, with the actor of its agent; nothing is wired to it yet.
    assert_eq!(h.spy.server.deny_open_approvals_of("ws_1", "agent:all"), 2);
    assert_eq!(
        h.spy.server.deny_open_approvals_of("ws_1", "agent:all"),
        0,
        "once"
    );
    assert!(ids(&list(&h, BEA).await).is_empty());
    for id in [&mine, &other] {
        let late = answer(&h, BEA, id, "approve").await;
        assert_eq!(
            (late.status, late.code()),
            (409, "approval_not_pending"),
            "{}",
            late.body
        );
        assert_eq!(late.body["error"]["state"], "denied");
    }
    let retry = agent_delete(&h, "hero", "del-1").await;
    assert_eq!(retry["error"]["code"], "approval_denied", "{retry}");
    assert_eq!(nodes(&h), 3);
}

#[tokio::test]
async fn the_end_of_a_grant_in_another_workspace_or_of_another_agent_denies_nothing() {
    let h = start().await;
    let id = ask(&h, "hero", "del-1").await;
    for (workspace, actor) in [("ws_2", "agent:all"), ("ws_1", "agent:other"), ("ws_1", "")] {
        assert_eq!(h.spy.server.deny_open_approvals_of(workspace, actor), 0);
    }
    assert_eq!(ids(&list(&h, BEA).await), [id]);
}

#[tokio::test]
async fn an_approved_request_whose_grant_ends_before_the_retry_is_denied_too() {
    let h = start().await;
    let id = ask(&h, "hero", "del-1").await;
    assert_eq!(answer(&h, BEA, &id, "approve").await.status, 200);
    assert_eq!(h.spy.server.deny_open_approvals_of("ws_1", "agent:all"), 1);
    let retry = agent_delete(&h, "hero", "del-1").await;
    let code = &retry["error"]["code"];
    assert_eq!(
        code, "approval_denied",
        "an ended grant's approval was used: {retry}"
    );
    assert_eq!(nodes(&h), 3);
}
