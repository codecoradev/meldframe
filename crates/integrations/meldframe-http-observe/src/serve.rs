//! The listener of the counters: `GET /metrics` and nothing else, on a loopback address, with no credential.

use crate::metrics::{Metrics, Source};
use axum::Router;
use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use std::sync::Arc;
use tokio::net::TcpListener;

/// The content type of the Prometheus text format.
const CONTENT_TYPE: &str = "text/plain; version=0.0.4; charset=utf-8";

#[derive(Clone)]
struct Scrape {
    metrics: Arc<Metrics>,
    source: Source,
}

/// Serves the counters on `listener` until the task is dropped. The caller binds it (and checked the address with
/// [`crate::parse_listen`]), so a port that is taken is an error at start.
pub async fn serve(
    listener: TcpListener,
    metrics: Arc<Metrics>,
    source: Source,
) -> std::io::Result<()> {
    let app = Router::new()
        .route("/metrics", get(scrape))
        .with_state(Scrape { metrics, source });
    axum::serve(listener, app).await
}

async fn scrape(State(s): State<Scrape>) -> Response {
    // The source may wait for the lock a write holds, so it is read where waiting blocks no runtime thread.
    let source = s.source.clone();
    let Ok(snapshot) = tokio::task::spawn_blocking(move || source()).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let mut response = s.metrics.render(snapshot).into_response();
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(CONTENT_TYPE));
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}
