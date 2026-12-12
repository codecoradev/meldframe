//! The counters, and the text they are served as (the Prometheus text format, version 0.0.4).
//!
//! What this crate counts itself, on the request path, is the requests (by route template and status class). What only
//! the server knows (the open live streams, the ops it applied, the approvals waiting, the open rooms) is read when the
//! counters are scraped, through the [`Source`] the host hands over, so no hot path of the server calls this crate.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The most route templates counted apart. A template is the router's own text, so the set is as large as the router
/// and no request can add one; the cap is a guard for a future router that matched on something wider.
const MAX_ROUTES: usize = 128;
/// The name the requests over the cap are counted under.
const OTHER: &str = "other";
/// The name a request that no route took is counted under (the gate of `/mcp`, the site, a 404).
pub const UNMATCHED: &str = "unmatched";

/// What the host reads from the server at each scrape.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// Open streams on `/v1/live/{file}` (one WebSocket is one stream).
    pub live_streams: u64,
    /// Ops written since the process started (a retried key that wrote nothing is not counted).
    pub ops_applied: u64,
    /// Approvals that wait for a person's answer, in every workspace.
    pub approvals_pending: u64,
    /// Files open in memory.
    pub open_rooms: u64,
}

/// The host's reader of the server's own numbers. It may take a lock the writers hold, so it is called on a blocking
/// thread.
pub type Source = Arc<dyn Fn() -> Snapshot + Send + Sync>;

/// The counters of one process.
#[derive(Debug, Default)]
pub struct Metrics {
    /// Requests by route template; the index of the array is the status class (1 to 5; 0 for anything else).
    requests: Mutex<BTreeMap<String, [u64; 6]>>,
    /// Responses with status 429 from the API (the per-address and per-principal budgets and the slots).
    rate_limited: AtomicU64,
}

impl Metrics {
    pub fn new() -> Self {
        Self::default()
    }

    /// Counts one answered request.
    pub fn request(&self, route: &str, status: u16) {
        let class = if (100..600).contains(&status) {
            usize::from(status / 100)
        } else {
            0
        };
        if status == 429 {
            self.rate_limited.fetch_add(1, Ordering::Relaxed);
        }
        let mut routes = self.requests.lock().unwrap_or_else(|p| p.into_inner());
        let key = if routes.contains_key(route) || routes.len() < MAX_ROUTES {
            route
        } else {
            OTHER
        };
        routes.entry(key.to_owned()).or_default()[class] += 1;
    }

    /// The counters and `snapshot` as the text a scraper reads.
    pub fn render(&self, snapshot: Snapshot) -> String {
        let mut out = String::new();
        out.push_str("# HELP meldframe_http_requests_total Requests answered, by the route template the router matched and the class of the status.\n");
        out.push_str("# TYPE meldframe_http_requests_total counter\n");
        let routes = self.requests.lock().unwrap_or_else(|p| p.into_inner());
        for (route, counts) in routes.iter() {
            for (class, n) in counts.iter().enumerate().filter(|(_, n)| **n > 0) {
                let class = if class == 0 {
                    "other".to_owned()
                } else {
                    format!("{class}xx")
                };
                let _ = writeln!(
                    out,
                    "meldframe_http_requests_total{{route=\"{}\",status_class=\"{class}\"}} {n}",
                    escape(route)
                );
            }
        }
        drop(routes);
        let one = |out: &mut String, name: &str, kind: &str, help: &str, value: u64| {
            let _ = write!(
                out,
                "# HELP {name} {help}\n# TYPE {name} {kind}\n{name} {value}\n"
            );
        };
        one(
            &mut out,
            "meldframe_http_rate_limited_total",
            "counter",
            "Responses with status 429 from the API routes (a refused connection never reaches a route and is not counted).",
            self.rate_limited.load(Ordering::Relaxed),
        );
        one(
            &mut out,
            "meldframe_live_streams",
            "gauge",
            "Open streams on the live socket.",
            snapshot.live_streams,
        );
        one(
            &mut out,
            "meldframe_ops_applied_total",
            "counter",
            "Ops written since the process started.",
            snapshot.ops_applied,
        );
        one(
            &mut out,
            "meldframe_approvals_pending",
            "gauge",
            "Approvals waiting for a person's answer.",
            snapshot.approvals_pending,
        );
        one(
            &mut out,
            "meldframe_open_rooms",
            "gauge",
            "Files open in memory.",
            snapshot.open_rooms,
        );
        out
    }
}

/// A label value: the backslash, the quote and the line break are the three the format escapes. A route template holds
/// none today; the escape keeps it so.
fn escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}
