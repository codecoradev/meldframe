//! The seam is synchronous and the server is not: the lookup of a session is called from the tasks of a multi-threaded
//! runtime (`IdentitySessions` is a `SessionLookup`). A call made there must answer, not panic, and many at once must
//! not starve the runtime that drives the database.

mod pg_common;

use meldframe_identity::IdentityStore;
use pg_common::build::*;
use pg_common::fresh;

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("a runtime")
}

#[test]
fn a_lookup_from_a_task_of_a_multi_thread_runtime_answers_in_place() {
    let Some(mut s) = fresh() else {
        return eprintln!("SKIPPED async_caller: the identity backend is not available");
    };
    let who = person(&mut s, 1);
    s.start_session(new_session(&who, 1), T0, &limits())
        .unwrap();
    let rt = runtime();
    let store = s.handle();
    let found = rt.block_on(async move {
        tokio::spawn(async move {
            let live = store
                .find_session(&session_name(1), T0 + 1, &limits())
                .unwrap();
            let none = store
                .find_session(&session_name(2), T0 + 1, &limits())
                .unwrap();
            (live.is_some(), none.is_some())
        })
        .await
        .unwrap()
    });
    assert_eq!(found, (true, false));
    drop(rt);
}

#[test]
fn many_tasks_calling_the_seam_at_once_all_answer_and_the_cap_still_holds() {
    let Some(mut s) = fresh() else {
        return eprintln!("SKIPPED async_caller: the identity backend is not available");
    };
    let who = person(&mut s, 1);
    let rt = runtime();
    let results = rt.block_on(async {
        let mut tasks = tokio::task::JoinSet::new();
        for i in 0..24u32 {
            let mut store = s.handle();
            let who = who.clone();
            tasks.spawn(async move {
                store
                    .start_session(new_session(&who, 100 + i), T0, &limits())
                    .map(|_| ())
            });
        }
        let mut out = Vec::new();
        while let Some(done) = tasks.join_next().await {
            out.push(done.unwrap());
        }
        out
    });
    assert_eq!(results.len(), 24);
    assert!(results.iter().all(Result::is_ok), "{results:?}");
    drop(rt);
    assert_eq!(
        s.sql()
            .number("select count(*) from sign_in_sessions where ended_at_ms is null"),
        10
    );
}
