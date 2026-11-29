//! What the two signals do: the first starts the shutdown, the second ends the process at once. The signals themselves
//! are fed by hand here; `shutdown_process.rs` sends the real ones.

use meldframe_http::Shutdown;
use meldframe_server::signals::drive;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::time::Duration;
use tokio::sync::mpsc;

#[tokio::test]
async fn the_first_signal_starts_the_shutdown_and_the_second_ends_the_process() {
    let (tx, mut rx) = mpsc::unbounded_channel::<()>();
    let shutdown = Shutdown::new();
    let (firsts, seconds) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
    let (f, s) = (firsts.clone(), seconds.clone());
    let driven = tokio::spawn(drive(
        async move || {
            rx.recv().await;
        },
        shutdown.clone(),
        move || {
            f.fetch_add(1, SeqCst);
        },
        move || {
            s.fetch_add(1, SeqCst);
        },
    ));
    // No signal: nothing happens.
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!shutdown.is_triggered());
    assert_eq!((firsts.load(SeqCst), seconds.load(SeqCst)), (0, 0));
    // The first one starts the shutdown and does not end the process.
    tx.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(2), shutdown.triggered())
        .await
        .expect("the first signal triggers the shutdown");
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!((firsts.load(SeqCst), seconds.load(SeqCst)), (1, 0));
    assert!(!driven.is_finished());
    // The second one is the order to leave now.
    tx.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(2), driven)
        .await
        .expect("the second signal ends the driver")
        .unwrap();
    assert_eq!((firsts.load(SeqCst), seconds.load(SeqCst)), (1, 1));
}
