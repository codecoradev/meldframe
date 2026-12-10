//! What a caller gets back: one JSON shape and one status per outcome, the same on both transports.

use crate::challenge::{Challenger, Unauthenticated};
use axum::{
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use meldframe_auth::Denial;
use meldframe_host::{Accepted, AcceptedKinds, ClientKind, Refusal, VersionRefusal};
use serde_json::{Value, json};
use std::time::Duration;

/// Why the submitter wrote nothing (or stopped part way).
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// A tool, the gate or the room refused: it has a stable `Refusal::code`.
    Refused(Refusal),
    /// A delete that asks the owner first (E2.4): `approval_required` until the owner answers, then `approval_denied` or
    /// `approval_expired`. `id` names the approval.
    Approval {
        code: &'static str,
        id: String,
        message: String,
    },
    /// An atomic batch was refused before any op was written: the op at `index` (from 0) would be refused.
    Batch { index: usize, refusal: Refusal },
    /// Not a refusal: the store is down, the registry is full. The text is for the log, not the caller.
    Unavailable(String),
    /// A limit of the server, not of the caller, refused a live handshake; it clears when something is released.
    Full(Capacity),
    /// Not a refusal either, but sending the same call again cannot succeed (the data cannot be stored).
    Permanent(String),
}

/// Which limit of the server refused a live handshake. Each has a code and a message of its own, so a caller can
/// tell them apart (`docs/error-codes.md`); all are 503 and retryable, with no time promised, because each clears
/// only when a connection leaves or a file has been idle long enough.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capacity {
    /// The live streams of a file or of the whole server are all taken.
    Streams,
    /// The files a workspace may hold open, or the files the server may hold open, are all taken.
    Files,
}

impl Capacity {
    /// The stable code of the refusal.
    pub fn code(self) -> &'static str {
        match self {
            Capacity::Streams => "stream_limit",
            Capacity::Files => "file_limit",
        }
    }

    fn message(self) -> &'static str {
        match self {
            Capacity::Streams => {
                "too many live streams are open for this file or on this server; connect again when one closes"
            }
            Capacity::Files => {
                "too many open files in this workspace or on this server; a file closes after 5 minutes with no use"
            }
        }
    }
}

impl From<Refusal> for Failure {
    fn from(r: Refusal) -> Self {
        Failure::Refused(r)
    }
}

/// A status and a JSON body: `{"accepted": [...]}` or `{"error": {"code", "message", "retryable"}}`.
#[derive(Debug)]
pub struct Reply {
    /// The HTTP status of the answer.
    pub status: StatusCode,
    /// `{"accepted": [...]}` or `{"error": {...}}`.
    pub body: Value,
    retry_after: Option<Duration>,
    /// Why a 401 is one (see [`Unauthenticated`]); `None` for every other answer.
    why: Option<Unauthenticated>,
    /// The `WWW-Authenticate` value a protected resource set on a 401, in place of the bare `Bearer`.
    challenge: Option<HeaderValue>,
}

impl Reply {
    fn error(status: u16, code: &str, message: &str, retryable: bool) -> Self {
        Reply {
            status: StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            body: json!({"error": {"code": code, "message": message, "retryable": retryable}}),
            retry_after: None,
            why: None,
            challenge: None,
        }
    }

    /// This answer with the challenge `c` says for it, when it is a 401 that `c` has a challenge for: the body and
    /// the status do not change, only the `WWW-Authenticate` header, which carries nothing a request wrote.
    #[cfg_attr(
        not(feature = "mcp"),
        allow(dead_code, reason = "only the MCP route puts a challenge on a 401")
    )]
    pub(crate) fn challenged(mut self, c: &Challenger) -> Self {
        if let Some(value) = self.why.and_then(|why| c.header(why)) {
            self.challenge = Some(value);
        }
        self
    }

    pub(crate) fn accepted(done: &[Accepted]) -> Self {
        let list: Vec<_> = done
            .iter()
            .map(|a| json!({"seq": a.seq, "written": a.written}))
            .collect();
        Reply {
            status: StatusCode::OK,
            body: json!({"accepted": list}),
            retry_after: None,
            why: None,
            challenge: None,
        }
    }

    /// A refusal: its status and code, plus `nodeId` for a conflict and `index` for an op of an atomic batch.
    fn refused(r: &Refusal, index: Option<usize>) -> Self {
        let status = match r {
            Refusal::Forbidden { .. } => 403,
            Refusal::QuotaExceeded { .. } | Refusal::RateExceeded { .. } => 429,
            Refusal::BatchTooLarge { .. } | Refusal::StorageExceeded { .. } => 413,
            Refusal::Conflict { .. } | Refusal::FilesFull { .. } => 409,
            Refusal::Invalid { .. } => 400,
            Refusal::DependencyRejected { .. } | Refusal::Apply(_) => 422,
        };
        let mut reply = Self::error(status, r.code(), &r.to_string(), r.retryable());
        if let Refusal::RateExceeded { retry_after_ms, .. } = r {
            reply.retry_after = Some(Duration::from_millis(*retry_after_ms));
        }
        if let Some(e) = reply.body["error"].as_object_mut() {
            if let Refusal::Conflict { node_id } = r {
                e.insert("nodeId".into(), json!(node_id));
            }
            if let Some(i) = index {
                e.insert("index".into(), json!(i));
            }
        }
        reply
    }

    pub fn failure(f: &Failure) -> Self {
        match f {
            Failure::Refused(r) => Self::refused(r, None),
            Failure::Batch { index, refusal } => Self::refused(refusal, Some(*index)),
            Failure::Approval { code, id, message } => {
                // Never retryable as it is: the call stays refused until the owner answers (or, for the limit,
                // until an approval frees its place), so a client must not send it again by itself.
                let status = if *code == "approval_limit" { 429 } else { 403 };
                let mut reply = Self::error(status, code, message, false);
                if let Some(e) = reply.body["error"]
                    .as_object_mut()
                    .filter(|_| !id.is_empty())
                {
                    e.insert("approvalId".into(), json!(id));
                }
                reply
            }
            Failure::Permanent(_) => Self::error(
                400,
                "invalid",
                "the store cannot hold this data; change it before sending it again",
                false,
            ),
            Failure::Full(c) => Self::error(503, c.code(), c.message(), true),
            Failure::Unavailable(_) => Self::error(
                503,
                "unavailable",
                "the server cannot take this call now; try again later",
                true,
            ),
        }
    }

    /// The live handshake found no free call place: one in a moment can succeed, so it says when to come back.
    pub(crate) fn server_busy() -> Self {
        let mut r = Self::error(
            503,
            "server_busy",
            "too many calls are in flight; connect again in a moment",
            true,
        );
        r.retry_after = Some(Duration::from_secs(1));
        r
    }

    /// No bearer credential to judge: the request has no `Authorization` header (and no cookie that counts on this
    /// route), or has one that is not exactly one `Bearer` token with text in it.
    pub(crate) fn unauthenticated() -> Self {
        Self::unauthorized(Unauthenticated::Missing)
    }

    /// A bearer token that the authenticator refused. The same code and words as [`Reply::unauthenticated`], so a
    /// caller cannot tell a token that never existed from one that expired; only the challenge of a protected
    /// resource differs (RFC 6750 section 3.1).
    pub(crate) fn token_refused() -> Self {
        Self::unauthorized(Unauthenticated::Invalid)
    }

    fn unauthorized(why: Unauthenticated) -> Self {
        let mut reply = Self::error(
            401,
            "unauthenticated",
            "send a valid token as `Authorization: Bearer <token>`",
            false,
        );
        reply.why = Some(why);
        reply
    }

    /// A request that authenticates by cookie, and is not a GET or a HEAD or asks to upgrade, did not come from the
    /// page of this server (ADR-0022). Not retryable as it is: only a request from the page changes the answer. What
    /// the request said of its origin is never repeated.
    pub(crate) fn origin_not_allowed() -> Self {
        Self::error(
            403,
            "origin_not_allowed",
            "a request that authenticates with a sign-in cookie must come from the page this server serves, and this one did not",
            false,
        )
    }

    /// The credential is valid, but this server does not accept its kind of client (U12).
    pub(crate) fn client_kind_refused(kind: ClientKind, accepted: AcceptedKinds) -> Self {
        Self::error(
            403,
            "client_kind_refused",
            &format!(
                "this server does not accept {kind} clients; it accepts: {}",
                accepted.names()
            ),
            false,
        )
    }

    /// The token is good and the agent behind it has no standing grant (ADR-0022): `403` with the code of `denial` and
    /// words that send the person to the Connected agents screen. Never a `401` and never a challenge, because a client
    /// that is challenged sends the person through authorization again and the answer would be the same; and never
    /// retryable as it is, because only the person's decision changes it. Nothing of the token, the subject or the client
    /// is repeated.
    pub(crate) fn grant_denied(denial: Denial) -> Self {
        let message = match denial {
            Denial::GrantPending => {
                "this agent has not been approved yet; the person it acts for approves it on the Connected agents screen, and then the call can be sent again"
            }
            Denial::GrantRevoked => {
                "this agent's access was ended; the person it acts for can allow it again on the Connected agents screen"
            }
            Denial::GrantRequiresSignIn => {
                "the person this agent acts for has not signed in to Meldframe yet; they sign in once, and then the call can be sent again"
            }
            Denial::GrantLimit => {
                "this person has the most agents connected that Meldframe allows; they remove one on the Connected agents screen"
            }
        };
        Self::error(403, denial.code(), message, false)
    }

    /// A person's credential reached a route that takes agents only (`/mcp` with the resource configured, ADR-0022
    /// slice 15c). Not retryable and never a challenge: signing in again as the same person changes nothing.
    #[cfg_attr(
        not(feature = "mcp"),
        allow(dead_code, reason = "only the MCP route refuses a person")
    )]
    pub(crate) fn agent_required() -> Self {
        Self::error(
            403,
            "agent_required",
            "this route is for agents; a person edits through the editor, and an agent connects with its own token",
            false,
        )
    }

    /// The credential is valid and its kind is served, but this build of the client is too old for the server, or did
    /// not say which build it is (E8.1.8). Not retryable: only an update changes the answer. The text a client sent is
    /// never repeated; a version that was read as numbers is.
    pub(crate) fn client_too_old(kind: ClientKind, why: VersionRefusal) -> Self {
        let message = match why {
            VersionRefusal::TooOld { claimed, min } => format!(
                "this {kind} client is version {claimed} and this server needs {min} or newer; update the app"
            ),
            VersionRefusal::Missing { min } | VersionRefusal::Malformed { min } => format!(
                "this server needs {kind} clients to be version {min} or newer and to say so in the \
                 X-Meldframe-Client-Version header as major.minor.patch; update the app"
            ),
        };
        Self::error(403, "client_too_old", &message, false)
    }

    pub(crate) fn rate_limited(wait: Duration) -> Self {
        let mut r = Self::error(
            429,
            "rate_limited",
            "too many calls; wait and send again",
            true,
        );
        r.retry_after = Some(wait);
        r
    }

    pub(crate) fn too_large(max: usize) -> Self {
        Self::error(
            413,
            "too_large",
            &format!("the request is larger than {max} bytes"),
            false,
        )
    }

    pub fn bad_request(why: &str) -> Self {
        Self::error(400, "bad_request", why, false)
    }

    pub(crate) fn request_timeout() -> Self {
        Self::error(
            408,
            "request_timeout",
            "the request body took too long to arrive",
            true,
        )
    }

    pub(crate) fn timeout() -> Self {
        Self::error(
            504,
            "timeout",
            "the call took too long; its ops may still be written, send it again with the same keys",
            true,
        )
    }

    pub(crate) fn internal() -> Self {
        Self::error(500, "internal", "the call failed inside the server", true)
    }
}

impl IntoResponse for Reply {
    fn into_response(self) -> Response {
        let mut res = (self.status, axum::Json(self.body)).into_response();
        let h = res.headers_mut();
        if let Some(w) = self.retry_after {
            let secs = w.as_secs() + u64::from(w.subsec_nanos() > 0);
            if let Ok(v) = HeaderValue::from_str(&secs.max(1).to_string()) {
                h.insert(header::RETRY_AFTER, v);
            }
        }
        if self.status == StatusCode::UNAUTHORIZED {
            let value = self
                .challenge
                .unwrap_or_else(|| HeaderValue::from_static("Bearer"));
            h.insert(header::WWW_AUTHENTICATE, value);
        }
        res
    }
}
