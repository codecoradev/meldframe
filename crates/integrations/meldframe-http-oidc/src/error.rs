//! What can go wrong between the server and the identity provider, and what each failure comes to for the app.
//!
//! Every error is a closed set of words with a stable [`code`](OidcError::code) for a log line. None of them holds
//! anything the provider said, an address, a token, or the credential of the client. `Display` and `Debug` write the
//! code and nothing else. The mapping to the app is two questions the caller asks:
//!
//! - [`OidcError::login_error`]: which of the eight `login_error` codes of ADR-0022 the person's browser is sent back
//!   with (`unavailable`, `exchange` or `token`; the others belong to the callback and the sign-up rules, not to this
//!   client).
//! - [`OidcError::refusal`]: for a caller that is not a login (the key set for an agent's token): `Some("unavailable")`
//!   when the answer is a `503` that the client may retry, `None` when the failure is not an outage.
//!
//! An outage is never a `401`: a client that is told its good credentials are bad throws them away (ADR-0022, Failure
//! modes). `identity_unavailable`, the code the ADR's failure-modes text names, is not added here: no route emits it
//! yet, and the one `docs/error-codes.md` lists today, `unavailable`, is what [`UNAVAILABLE`] is.

use meldframe_oidc::{IdTokenError, JwksError};
use std::fmt;

/// The refusal code of an outage, the one `docs/error-codes.md` lists (HTTP `503`, retryable).
pub const UNAVAILABLE: &str = "unavailable";

/// Why no usable answer came from the provider: the network, the time, or an answer that is not a good reply at the
/// level of HTTP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// The connection failed or was closed before a whole reply.
    Unreachable,
    /// The exchange did not finish in time (5 seconds at most).
    Timeout,
    /// The provider answered `5xx`.
    Server,
    /// Any other status than the one the request expects (and no OAuth error object with it).
    Status,
    /// The provider answered with a redirect. None is followed.
    Redirect,
    /// The reply is over 64 KiB, by its length or by what arrived.
    TooLarge,
    /// The `Content-Type` is not one the request accepts (JSON), or is given twice.
    ContentType,
    /// The reply carries a `Content-Encoding` other than `identity`.
    ContentEncoding,
    /// The body is not one JSON object: not JSON, not UTF-8, empty, trailing text, or a member name twice.
    NotJson,
    /// The TLS handshake failed: the provider's certificate is not one the client trusts for that name (an authority it
    /// does not know, a name that is not in the certificate, a certificate that is over or not yet valid), or what
    /// answered did not speak TLS. No request was sent.
    Tls,
    /// No attempt was made: the last one was too recent (a fetch is tried at most once a minute, or once in five
    /// seconds while nothing is held) and nothing held can answer.
    Backoff,
}

impl Cause {
    pub fn code(&self) -> &'static str {
        match self {
            Cause::Unreachable => "provider_unreachable",
            Cause::Timeout => "provider_timeout",
            Cause::Server => "provider_server_error",
            Cause::Status => "provider_status",
            Cause::Redirect => "provider_redirect",
            Cause::TooLarge => "provider_reply_too_large",
            Cause::ContentType => "provider_content_type",
            Cause::ContentEncoding => "provider_content_encoding",
            Cause::NotJson => "provider_not_json",
            Cause::Tls => "provider_tls",
            Cause::Backoff => "provider_backoff",
        }
    }
}

/// The endpoints of the discovery document that the client reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endpoint {
    Authorization,
    Token,
    JwksUri,
    EndSession,
}

/// What a document the provider served (the discovery document or the key set) breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentProblem {
    /// The discovery document is JSON but not what it must be: a member of the wrong type, or one that is missing.
    DiscoveryMalformed,
    /// Its `issuer` is not the configured issuer, to the byte.
    DiscoveryIssuer,
    /// An endpoint is not a plain address that the client may use (https or loopback http, no query, no fragment).
    DiscoveryEndpoint(Endpoint),
    /// An endpoint is on another origin than the issuer (and the settings do not allow it).
    DiscoveryOrigin(Endpoint),
    /// `response_types_supported` is there and does not hold `code`.
    DiscoveryResponseType,
    /// `code_challenge_methods_supported` is there and does not hold `S256`.
    DiscoveryPkce,
    /// `id_token_signing_alg_values_supported` is there and does not hold `RS256`.
    DiscoveryAlgorithm,
    /// `token_endpoint_auth_methods_supported` is there and holds neither `client_secret_basic` nor
    /// `client_secret_post`.
    DiscoveryClientAuth,
    /// The key set is refused whole (see [`JwksError`]).
    KeySet(JwksError),
    /// The key set holds no key that a token can be checked with, so it replaces nothing.
    KeySetEmpty,
}

impl DocumentProblem {
    pub fn code(&self) -> &'static str {
        use Endpoint::{Authorization, EndSession, JwksUri, Token};
        match self {
            DocumentProblem::DiscoveryMalformed => "discovery_malformed",
            DocumentProblem::DiscoveryIssuer => "discovery_issuer_mismatch",
            DocumentProblem::DiscoveryEndpoint(Authorization) => {
                "discovery_authorization_endpoint_invalid"
            }
            DocumentProblem::DiscoveryEndpoint(Token) => "discovery_token_endpoint_invalid",
            DocumentProblem::DiscoveryEndpoint(JwksUri) => "discovery_jwks_uri_invalid",
            DocumentProblem::DiscoveryEndpoint(EndSession) => {
                "discovery_end_session_endpoint_invalid"
            }
            DocumentProblem::DiscoveryOrigin(Authorization) => {
                "discovery_authorization_endpoint_origin"
            }
            DocumentProblem::DiscoveryOrigin(Token) => "discovery_token_endpoint_origin",
            DocumentProblem::DiscoveryOrigin(JwksUri) => "discovery_jwks_uri_origin",
            DocumentProblem::DiscoveryOrigin(EndSession) => "discovery_end_session_endpoint_origin",
            DocumentProblem::DiscoveryResponseType => "discovery_response_type_unsupported",
            DocumentProblem::DiscoveryPkce => "discovery_pkce_unsupported",
            DocumentProblem::DiscoveryAlgorithm => "discovery_algorithm_unsupported",
            DocumentProblem::DiscoveryClientAuth => "discovery_client_auth_unsupported",
            DocumentProblem::KeySet(JwksError::TooLarge) => "keys_too_large",
            DocumentProblem::KeySet(JwksError::Malformed) => "keys_malformed",
            DocumentProblem::KeySet(JwksError::TooManyKeys) => "keys_too_many",
            DocumentProblem::KeySet(JwksError::DuplicateKid) => "keys_duplicate_kid",
            DocumentProblem::KeySetEmpty => "keys_none_usable",
        }
    }
}

/// The error an OAuth token endpoint answers with (RFC 6749 section 5.2). A value the client does not know is
/// `Other`: the provider's own text is never kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    InvalidRequest,
    InvalidClient,
    InvalidGrant,
    UnauthorizedClient,
    UnsupportedGrantType,
    InvalidScope,
    Other,
}

impl Refusal {
    pub(crate) fn of(error: &str) -> Refusal {
        match error {
            "invalid_request" => Refusal::InvalidRequest,
            "invalid_client" => Refusal::InvalidClient,
            "invalid_grant" => Refusal::InvalidGrant,
            "unauthorized_client" => Refusal::UnauthorizedClient,
            "unsupported_grant_type" => Refusal::UnsupportedGrantType,
            "invalid_scope" => Refusal::InvalidScope,
            _ => Refusal::Other,
        }
    }
}

/// What the code exchange breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExchangeProblem {
    /// The `code` is empty, over 512 bytes or not visible ASCII: refused with no call to the provider.
    CodeInvalid,
    /// The token endpoint answered with an OAuth error.
    Refused(Refusal),
    /// A `200` whose body is not a token response: no `access_token`, or one that is not a string.
    NoAccessToken,
    /// A `200` whose `token_type` is not `Bearer` (compared without regard to case).
    TokenType,
    /// A `200` with no `id_token`, which the code flow with `openid` must return.
    NoIdToken,
}

impl ExchangeProblem {
    pub fn code(&self) -> &'static str {
        match self {
            ExchangeProblem::CodeInvalid => "exchange_code_invalid",
            ExchangeProblem::Refused(Refusal::InvalidRequest) => "exchange_invalid_request",
            ExchangeProblem::Refused(Refusal::InvalidClient) => "exchange_invalid_client",
            ExchangeProblem::Refused(Refusal::InvalidGrant) => "exchange_invalid_grant",
            ExchangeProblem::Refused(Refusal::UnauthorizedClient) => "exchange_unauthorized_client",
            ExchangeProblem::Refused(Refusal::UnsupportedGrantType) => {
                "exchange_unsupported_grant_type"
            }
            ExchangeProblem::Refused(Refusal::InvalidScope) => "exchange_invalid_scope",
            ExchangeProblem::Refused(Refusal::Other) => "exchange_refused",
            ExchangeProblem::NoAccessToken => "exchange_no_access_token",
            ExchangeProblem::TokenType => "exchange_token_type",
            ExchangeProblem::NoIdToken => "exchange_no_id_token",
        }
    }
}

/// What the grant revoke breaks (ADR-0022, slice 16b). None of these is an outage: the provider answered, or the call was
/// never made, and what it said is not kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevokeProblem {
    /// The subject or the client id is not one the provider could have issued (empty, too long, or a character that is
    /// not allowed): refused with no call to the provider.
    InputInvalid,
    /// `401`: the provider does not know the client or its secret.
    Unauthorized,
    /// `403`: the client may not revoke grants.
    Forbidden,
    /// Any other `4xx`: the provider did not take the request (a body it did not like, a type it does not read, too
    /// much of it).
    Refused,
    /// A `200` whose body has no `revoked` that is `true` or `false`.
    NoAnswer,
}

impl RevokeProblem {
    pub fn code(&self) -> &'static str {
        match self {
            RevokeProblem::InputInvalid => "revoke_input_invalid",
            RevokeProblem::Unauthorized => "revoke_unauthorized",
            RevokeProblem::Forbidden => "revoke_forbidden",
            RevokeProblem::Refused => "revoke_refused",
            RevokeProblem::NoAnswer => "revoke_no_answer",
        }
    }
}

/// A failure of the client, in five kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OidcError {
    /// No usable answer: an outage, or a provider (or something in front of it) that does not speak HTTP and JSON as
    /// it must. Retryable; a `503`, never a `401`.
    Unavailable(Cause),
    /// The provider answered, and what it served breaks a rule of ours. Nothing is retried at once, and the person is
    /// told the provider is unavailable, because nothing can be done with it.
    Document(DocumentProblem),
    /// The code exchange failed.
    Exchange(ExchangeProblem),
    /// The ID token broke a rule of `meldframe-oidc`.
    Token(IdTokenError),
    /// The grant revoke broke a rule, or the provider refused it.
    Revoke(RevokeProblem),
}

impl OidcError {
    /// A stable code for a log line; the same text as `Display`. It repeats nothing of what the provider said.
    pub fn code(&self) -> &'static str {
        match self {
            OidcError::Unavailable(cause) => cause.code(),
            OidcError::Document(problem) => problem.code(),
            OidcError::Exchange(problem) => problem.code(),
            OidcError::Token(error) => error.code(),
            OidcError::Revoke(problem) => problem.code(),
        }
    }

    /// The `login_error` of the page the person is sent back to (ADR-0022: eight stable codes, no detail):
    /// `unavailable` for an outage or a document that cannot be used, `exchange` for a failed code exchange, `token`
    /// for an ID token that broke a rule.
    pub fn login_error(&self) -> &'static str {
        match self {
            OidcError::Unavailable(_) | OidcError::Document(_) => "unavailable",
            // The revoke is no part of a login and the page never meets it; the word is the cautious one.
            OidcError::Exchange(_) | OidcError::Revoke(_) => "exchange",
            OidcError::Token(error) => error.login_error(),
        }
    }

    /// The refusal code of the app for a caller that is no login: [`UNAVAILABLE`] for an outage or a document that
    /// cannot be used, `None` for a failure that is not one (a refused code, a bad token).
    pub fn refusal(&self) -> Option<&'static str> {
        self.is_outage().then_some(UNAVAILABLE)
    }

    /// Whether the failure is the provider's and not the caller's: retry later, and do not blame the credential.
    pub fn is_outage(&self) -> bool {
        matches!(self, OidcError::Unavailable(_) | OidcError::Document(_))
    }
}

impl fmt::Display for OidcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for OidcError {}
