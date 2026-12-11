//! Reading the answer of the changes route (`GET /v1/files/{file}/changes?after=N`) into what the app layer takes: the polling
//! fallback of a connection that cannot keep the live socket. Each op of a page is the `Frame::Event` the live socket would have
//! sent for it, and a marker is the `Frame::Resync`, so the app layer reads one history from both and keeps no rule of this
//! transport (a repeated op is its `Duplicate`, a hole is its gap).

use crate::load::Problem;
use crate::request::{Answer, NoAnswer};
use meldframe_app_model::{Action, Frame};
use meldframe_protocol::ChangesPage;
use serde_json::Value;

/// What the answer of the route is: a page of changes, or what is wrong with reaching the server. A file the server does not
/// know is an empty page (it comes to exist with its first op), but only when the answer is the server's own `not_found`: the
/// 404 of a server that has no such route, or of a proxy, is a problem, because it would read as a quiet file for ever.
pub fn of_changes(answer: Result<Answer, NoAnswer>) -> Result<ChangesPage, Problem> {
    match answer {
        Err(NoAnswer) => Err(Problem::Server { status: 0 }),
        Ok((404, text)) if is_not_found(&text) => Ok(ChangesPage {
            seq: 0,
            events: Vec::new(),
            more: false,
            resync: None,
        }),
        Ok((200, text)) => serde_json::from_str(&text).map_err(|_| Problem::Server { status: 200 }),
        Ok((status, _)) => Err(Problem::of_status(status)),
    }
}

fn is_not_found(text: &str) -> bool {
    serde_json::from_str::<Value>(text)
        .is_ok_and(|v| v.pointer("/error/code").and_then(Value::as_str) == Some("not_found"))
}

/// The actions of a page, in order: the ops after `held` (the number of the last op the app has) as events (an op at or below
/// it is one the app has, and is left out here as it would be a `Duplicate` there), then the marker if the server sent one. The
/// number reached is the last op's, or `held` when there is none.
pub fn page_actions(page: ChangesPage, held: u64, now_ms: u64) -> (Vec<Action>, u64) {
    let mut reached = held;
    let mut actions = Vec::with_capacity(page.events.len() + 1);
    for change in page.events {
        // The page is in order and after the number: one that is not is the server's mistake, and is not fed on.
        if change.seq <= reached {
            continue;
        }
        reached = change.seq;
        actions.push(Action::Frame {
            now_ms,
            frame: Frame::Event {
                seq: change.seq,
                actor: change.actor,
                key: Some(change.key),
                command: change.command,
            },
        });
    }
    if let Some(marker) = page.resync {
        actions.push(Action::Frame {
            now_ms,
            frame: Frame::Resync {
                after_seq: marker.after_seq,
                latest_seq: marker.latest_seq,
            },
        });
    }
    (actions, reached)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVENT: &str =
        r#"{"seq":4,"actor":"a","key":"k4","command":{"type":"removeNode","id":"x"}}"#;

    fn page(body: &str) -> ChangesPage {
        of_changes(Ok((200, body.into()))).expect("a page")
    }

    #[test]
    fn a_page_is_its_events_in_order_and_what_follows() {
        let p = page(&format!(r#"{{"seq":9,"events":[{EVENT}],"more":true}}"#));
        assert_eq!(
            (p.seq, p.events.len(), p.more, p.resync),
            (9, 1, true, None)
        );
        let p = page(r#"{"seq":0,"events":[]}"#);
        assert!(!p.more, "`more` is left out when there is none");
    }

    #[test]
    fn a_missing_file_is_an_empty_page_only_when_the_server_says_so() {
        let own = r#"{"error":{"code":"not_found","message":"m","retryable":false}}"#;
        let empty = of_changes(Ok((404, own.into()))).expect("an empty page");
        assert_eq!((empty.seq, empty.events.len(), empty.more), (0, 0, false));
        // No such route, or a proxy's page: not a quiet file.
        for text in ["", "<h1>404</h1>", r#"{"error":{"code":"other"}}"#, "[]"] {
            assert_eq!(
                of_changes(Ok((404, text.into()))).unwrap_err(),
                Problem::Server { status: 404 },
                "{text}"
            );
        }
    }

    #[test]
    fn a_failure_is_a_problem_by_status_and_no_text_of_the_server_is_kept() {
        assert_eq!(
            of_changes(Ok((401, "x".into()))).unwrap_err(),
            Problem::Refused { status: 401 }
        );
        assert_eq!(
            of_changes(Ok((403, String::new()))).unwrap_err(),
            Problem::Refused { status: 403 }
        );
        assert_eq!(
            of_changes(Ok((429, String::new()))).unwrap_err(),
            Problem::Server { status: 429 }
        );
        assert_eq!(
            of_changes(Err(NoAnswer)).unwrap_err(),
            Problem::Server { status: 0 }
        );
        for text in [
            "",
            "[]",
            r#"{"seq":-1,"events":[]}"#,
            r#"{"seq":1}"#,
            r#"{"seq":1,"events":[{"seq":1}]}"#,
            r#"{"seq":1,"events":[{"seq":1,"actor":"a","key":"k","command":{"type":"nope"}}]}"#,
        ] {
            assert_eq!(
                of_changes(Ok((200, text.into()))).unwrap_err(),
                Problem::Server { status: 200 },
                "{text}"
            );
        }
    }

    fn kinds(actions: &[Action]) -> Vec<String> {
        actions
            .iter()
            .map(|a| match a {
                Action::Frame {
                    frame: Frame::Event { seq, key, .. },
                    ..
                } => format!("event {seq} {}", key.as_deref().unwrap_or("-")),
                Action::Frame {
                    frame:
                        Frame::Resync {
                            after_seq,
                            latest_seq,
                        },
                    ..
                } => format!("resync {after_seq} {latest_seq}"),
                other => format!("other {other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_actions_are_the_live_frames_and_the_number_is_the_last_number() {
        let two = format!(
            r#"{{"seq":6,"events":[{EVENT},{{"seq":5,"actor":"b","key":"k5","command":{{"type":"removeNode","id":"y"}}}}]}}"#
        );
        let (actions, reached) = page_actions(page(&two), 3, 7);
        assert_eq!(kinds(&actions), ["event 4 k4", "event 5 k5"]);
        assert_eq!(reached, 5);
        assert!(matches!(actions[0], Action::Frame { now_ms: 7, .. }));
        let (none, reached) = page_actions(page(r#"{"seq":3,"events":[]}"#), 3, 0);
        assert!(none.is_empty());
        assert_eq!(reached, 3);
    }

    #[test]
    fn an_op_at_or_below_the_number_and_one_out_of_order_are_not_fed_on() {
        let body = format!(
            r#"{{"seq":6,"events":[{EVENT},{{"seq":3,"actor":"a","key":"k3","command":{{"type":"removeNode","id":"z"}}}},{{"seq":4,"actor":"a","key":"k4","command":{{"type":"removeNode","id":"x"}}}}]}}"#
        );
        let (actions, reached) = page_actions(page(&body), 3, 0);
        assert_eq!(kinds(&actions), ["event 4 k4"]);
        assert_eq!(reached, 4);
        let (actions, reached) = page_actions(page(&body), 4, 0);
        assert!(actions.is_empty());
        assert_eq!(reached, 4);
    }

    #[test]
    fn a_marker_is_the_resync_frame_after_the_events() {
        let body = r#"{"seq":3,"events":[],"resync":{"afterSeq":3,"latestSeq":3}}"#;
        let (actions, reached) = page_actions(page(body), 9, 0);
        assert_eq!(kinds(&actions), ["resync 3 3"]);
        assert_eq!(
            reached, 9,
            "the marker does not move the number: the app says where to start again"
        );
    }

    #[test]
    fn a_marker_against_an_empty_file_is_the_resync_to_nothing() {
        // The server's answer to a page that holds number 9 against a file with no ops (empty, or restored from before).
        let body = r#"{"seq":0,"events":[],"resync":{"afterSeq":0,"latestSeq":0}}"#;
        let (actions, reached) = page_actions(page(body), 9, 0);
        assert_eq!(kinds(&actions), ["resync 0 0"]);
        assert_eq!(reached, 9);
    }
}
