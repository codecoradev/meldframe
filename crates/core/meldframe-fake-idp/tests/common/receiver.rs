//! The relying party's back-channel logout address, as a test runs it: what it was sent, and the status it answers.

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::routing::post;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

#[derive(Default)]
struct Seen {
    posts: Mutex<Vec<(String, String)>>,
    status: AtomicU16,
}

pub struct Receiver {
    pub url: String,
    seen: Arc<Seen>,
    task: JoinHandle<()>,
}

impl Receiver {
    /// Each request as the content type it came with and its body.
    pub fn posts(&self) -> Vec<(String, String)> {
        self.seen.posts.lock().unwrap().clone()
    }
    /// The `logout_token` of each request, in order.
    pub fn tokens(&self) -> Vec<String> {
        self.posts()
            .iter()
            .map(|(_, body)| {
                let form: Vec<(String, String)> = serde_urlencoded::from_str(body).unwrap();
                form.into_iter()
                    .find(|(name, _)| name == "logout_token")
                    .expect("a logout_token field")
                    .1
            })
            .collect()
    }
    pub fn answer(&self, status: u16) {
        self.seen.status.store(status, Ordering::SeqCst);
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn take(State(seen): State<Arc<Seen>>, headers: HeaderMap, body: Bytes) -> StatusCode {
    let kind = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    seen.posts
        .lock()
        .unwrap()
        .push((kind, String::from_utf8_lossy(&body).into_owned()));
    StatusCode::from_u16(seen.status.load(Ordering::SeqCst)).unwrap_or(StatusCode::OK)
}

/// Listens on loopback and answers `200` until told otherwise.
pub async fn receiver() -> Receiver {
    let seen = Arc::new(Seen {
        status: AtomicU16::new(200),
        ..Seen::default()
    });
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let url = format!("http://{}/logout", listener.local_addr().unwrap());
    let app = Router::new()
        .route("/logout", post(take))
        .with_state(seen.clone());
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Receiver { url, seen, task }
}
