//! One bounded exchange with the provider: the only code in the crate that touches the network.
//!
//! What every call has (ADR-0022, Bounds on every input; Meldframe has no outbound URL an attacker influences, so the
//! defence is these limits and nothing more):
//!
//! - the address is a [`Target`] (a plain address, http on loopback in this build), so nothing else can be called;
//! - a time limit on the whole exchange, connection and body included (5 seconds at most), so a provider that answers
//!   a byte at a time is cut off as one that does not answer;
//! - no redirect is followed: a `3xx` is an answer of its own and the address it names is never asked;
//! - at most 64 KiB of reply, by its announced length and by what arrives (a chunked body has no length);
//! - no system proxy, no decompression (`Accept-Encoding: identity`, and a reply that has another `Content-Encoding`
//!   is refused), and one connection for each request, so a `POST` is never sent twice on a connection that went stale;
//! - a body is JSON only when its `Content-Type` is one the request accepts, given once, with no parameter but
//!   `charset=utf-8`.
//!
//! What a status means is not decided here: the caller reads [`Reply::status`].

use crate::error::Cause;
use crate::settings::Settings;
use crate::target::Target;
use meldframe_oidc::strict_object;
use reqwest::header::{ACCEPT, ACCEPT_ENCODING, AUTHORIZATION, CONTENT_ENCODING, CONTENT_TYPE};
use reqwest::{Client, RequestBuilder, redirect};
use serde_json::{Map, Value};
use std::fmt;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};

/// The most a reply body may hold (ADR-0022: every Gatehouse response is read with a limit of 64 KiB).
pub const MAX_REPLY: usize = 64 * 1024;

/// The client of one provider.
#[derive(Debug)]
pub(crate) struct Fetcher {
    client: Client,
    requests: AtomicU64,
}

/// A reply read to its end: the status, the `Content-Type` headers and the body.
pub(crate) struct Reply {
    pub status: u16,
    content_types: Vec<Option<String>>,
    pub body: Vec<u8>,
}

impl Fetcher {
    pub(crate) fn new(settings: &Settings) -> Option<Fetcher> {
        let client = Client::builder()
            .redirect(redirect::Policy::none())
            .timeout(settings.timeout)
            .connect_timeout(settings.timeout)
            .no_proxy()
            .http1_only()
            // A connection is used once: a `POST` is never sent again on a connection the provider closed.
            .pool_max_idle_per_host(0)
            // `localhost` is the one name that is looked up, and it is looked up here, not in the resolver: it can only
            // mean the loopback address (the port is the one of the URL).
            .resolve("localhost", SocketAddr::from(([127, 0, 0, 1], 0)))
            .user_agent("meldframe-oidc-client")
            .build()
            .ok()?;
        Some(Fetcher {
            client,
            requests: AtomicU64::new(0),
        })
    }

    /// How many requests have been sent (attempts, whatever came of them).
    pub(crate) fn requests(&self) -> u64 {
        self.requests.load(Ordering::SeqCst)
    }

    pub(crate) async fn get(&self, target: &Target) -> Result<Reply, Cause> {
        let request = self
            .client
            .get(target.as_str())
            .header(ACCEPT, "application/json")
            .header(ACCEPT_ENCODING, "identity");
        self.send(request).await
    }

    /// A form `POST`. `authorization` is the whole header value of a `client_secret_basic` request.
    pub(crate) async fn post_form(
        &self,
        target: &Target,
        authorization: Option<String>,
        body: String,
    ) -> Result<Reply, Cause> {
        self.post(
            target,
            "application/x-www-form-urlencoded",
            authorization,
            body,
        )
        .await
    }

    /// A JSON `POST`, authenticated like [`Fetcher::post_form`].
    pub(crate) async fn post_json(
        &self,
        target: &Target,
        authorization: Option<String>,
        body: String,
    ) -> Result<Reply, Cause> {
        self.post(target, "application/json", authorization, body)
            .await
    }

    async fn post(
        &self,
        target: &Target,
        content_type: &str,
        authorization: Option<String>,
        body: String,
    ) -> Result<Reply, Cause> {
        let mut request = self
            .client
            .post(target.as_str())
            .header(ACCEPT, "application/json")
            .header(ACCEPT_ENCODING, "identity")
            .header(CONTENT_TYPE, content_type);
        if let Some(value) = authorization {
            // Marked sensitive so that no `Debug` of the request shows the secret.
            let mut value =
                reqwest::header::HeaderValue::from_str(&value).map_err(|_| Cause::Status)?;
            value.set_sensitive(true);
            request = request.header(AUTHORIZATION, value);
        }
        self.send(request.body(body)).await
    }

    async fn send(&self, request: RequestBuilder) -> Result<Reply, Cause> {
        self.requests.fetch_add(1, Ordering::SeqCst);
        let mut response = request.send().await.map_err(cause_of)?;
        let status = response.status();
        if status.is_redirection() {
            return Err(Cause::Redirect);
        }
        let headers = response.headers();
        let content_types = headers
            .get_all(CONTENT_TYPE)
            .iter()
            .map(|v| v.to_str().ok().map(str::to_owned))
            .collect();
        let encoded = headers.get_all(CONTENT_ENCODING).iter().any(|v| {
            !v.to_str()
                .is_ok_and(|v| v.trim().eq_ignore_ascii_case("identity"))
        });
        if encoded {
            return Err(Cause::ContentEncoding);
        }
        if response
            .content_length()
            .is_some_and(|n| n > MAX_REPLY as u64)
        {
            return Err(Cause::TooLarge);
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(cause_of)? {
            if body.len() + chunk.len() > MAX_REPLY {
                return Err(Cause::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        Ok(Reply {
            status: status.as_u16(),
            content_types,
            body,
        })
    }
}

fn cause_of(error: reqwest::Error) -> Cause {
    if error.is_timeout() {
        Cause::Timeout
    } else if error.is_redirect() {
        Cause::Redirect
    } else {
        Cause::Unreachable
    }
}

impl fmt::Debug for Reply {
    /// The status and the size: a body may hold a token, and none reaches a log line through `{:?}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reply")
            .field("status", &self.status)
            .field("body_len", &self.body.len())
            .finish()
    }
}

impl Reply {
    /// Whether the one `Content-Type` of the reply is one of `accepted` (media types, lower case): compared without
    /// regard to case, with no parameter but `charset=utf-8`, and nothing in front of it or behind it. Two headers, or
    /// none, are refused.
    pub(crate) fn is(&self, accepted: &[&str]) -> bool {
        let [Some(value)] = self.content_types.as_slice() else {
            return false;
        };
        let mut parts = value.split(';');
        let media = parts.next().unwrap_or("").trim();
        let parameters_ok = parts.all(|p| {
            let p = p.trim();
            p.len() == "charset=utf-8".len() && p.eq_ignore_ascii_case("charset=utf-8")
        });
        parameters_ok && accepted.iter().any(|a| media.eq_ignore_ascii_case(a))
    }

    /// The body as the one JSON object it must be, when the `Content-Type` is one of `accepted`.
    pub(crate) fn object(&self, accepted: &[&str]) -> Result<Map<String, Value>, Cause> {
        if !self.is(accepted) {
            return Err(Cause::ContentType);
        }
        strict_object(&self.body).ok_or(Cause::NotJson)
    }
}
