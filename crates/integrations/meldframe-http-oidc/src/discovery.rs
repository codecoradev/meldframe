//! The discovery document of the provider, read once and held as the endpoints the client may call.
//!
//! The document is the provider's word about where its endpoints are, so it is read as strictly as a token: one JSON
//! object with no member twice (the strict reader of `meldframe-oidc`), and then these rules, in this order:
//!
//! 1. `issuer` is the configured issuer, to the byte (OpenID Connect Discovery 1.0 section 4.3: a mismatch means the
//!    document is not the issuer's, and nothing in it is used).
//! 2. `authorization_endpoint`, `token_endpoint` and `jwks_uri` are there, and `end_session_endpoint` is a plain
//!    address when it is there. Each is a [`Target`] (a plain address this build can reach) and on the origin of the
//!    issuer, unless the settings allow another: the token endpoint is sent the client secret, so a document cannot
//!    send it elsewhere.
//! 3. What the client needs of the provider is not ruled out when the document lists it: `code` in
//!    `response_types_supported`, `S256` in `code_challenge_methods_supported`, `RS256` in
//!    `id_token_signing_alg_values_supported`, and `client_secret_basic` or `client_secret_post` in
//!    `token_endpoint_auth_methods_supported`. A list that is not there rules nothing out (RFC 8414 gives each a
//!    default, and a provider that leaves one out is not refused for it); a list that is not an array of strings is
//!    refused.
//!
//! `client_secret_basic` is used when the provider allows it, which is also what RFC 8414 says when the list is left
//! out; `client_secret_post` only when it does not.

use crate::error::{DocumentProblem as Problem, Endpoint, OidcError};
use crate::settings::Settings;
use crate::target::Target;
use serde_json::{Map, Value};

/// How the client proves who it is at the token endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientAuth {
    /// `Authorization: Basic` (RFC 6749 section 2.3.1).
    Basic,
    /// `client_id` and `client_secret` in the form.
    Post,
}

/// The endpoints of the provider, checked.
#[derive(Debug)]
pub struct Discovery {
    authorization: Target,
    token: Target,
    jwks: Target,
    end_session: Option<Target>,
    auth: ClientAuth,
    iss_in_response: bool,
}

impl Discovery {
    pub(crate) fn parse(
        doc: &Map<String, Value>,
        settings: &Settings,
    ) -> Result<Discovery, OidcError> {
        let bad = |problem| OidcError::Document(problem);
        match doc.get("issuer") {
            Some(Value::String(issuer)) if *issuer == settings.issuer => {}
            Some(Value::String(_)) => return Err(bad(Problem::DiscoveryIssuer)),
            _ => return Err(bad(Problem::DiscoveryMalformed)),
        }
        let endpoint = |name: &str, which: Endpoint| -> Result<Target, OidcError> {
            let Some(Value::String(url)) = doc.get(name) else {
                return Err(bad(Problem::DiscoveryMalformed));
            };
            let target = Target::parse(url).map_err(|_| bad(Problem::DiscoveryEndpoint(which)))?;
            if !settings.other_origins && target.origin() != settings.issuer_target.origin() {
                return Err(bad(Problem::DiscoveryOrigin(which)));
            }
            Ok(target)
        };
        let authorization = endpoint("authorization_endpoint", Endpoint::Authorization)?;
        let token = endpoint("token_endpoint", Endpoint::Token)?;
        let jwks = endpoint("jwks_uri", Endpoint::JwksUri)?;
        let end_session = match doc.get("end_session_endpoint") {
            None => None,
            Some(_) => Some(endpoint("end_session_endpoint", Endpoint::EndSession)?),
        };
        if let Some(types) = words(doc, "response_types_supported")?
            && !types.contains(&"code")
        {
            return Err(bad(Problem::DiscoveryResponseType));
        }
        if let Some(methods) = words(doc, "code_challenge_methods_supported")?
            && !methods.contains(&"S256")
        {
            return Err(bad(Problem::DiscoveryPkce));
        }
        if let Some(algorithms) = words(doc, "id_token_signing_alg_values_supported")?
            && !algorithms.contains(&"RS256")
        {
            return Err(bad(Problem::DiscoveryAlgorithm));
        }
        let auth = match words(doc, "token_endpoint_auth_methods_supported")? {
            None => ClientAuth::Basic,
            Some(methods) if methods.contains(&"client_secret_basic") => ClientAuth::Basic,
            Some(methods) if methods.contains(&"client_secret_post") => ClientAuth::Post,
            Some(_) => return Err(bad(Problem::DiscoveryClientAuth)),
        };
        let iss_in_response =
            doc.get("authorization_response_iss_parameter_supported") == Some(&Value::Bool(true));
        Ok(Discovery {
            authorization,
            token,
            jwks,
            end_session,
            auth,
            iss_in_response,
        })
    }

    /// Where the browser is sent to sign in.
    pub fn authorization_endpoint(&self) -> &str {
        self.authorization.as_str()
    }

    /// Where the code is exchanged.
    pub fn token_endpoint(&self) -> &str {
        self.token.as_str()
    }

    /// Where the key set is.
    pub fn jwks_uri(&self) -> &str {
        self.jwks.as_str()
    }

    /// Where the browser is sent to sign out of the provider, when the provider has such a page.
    pub fn end_session_endpoint(&self) -> Option<&str> {
        self.end_session.as_ref().map(Target::as_str)
    }

    /// How the client proves who it is at the token endpoint.
    pub fn client_auth(&self) -> ClientAuth {
        self.auth
    }

    /// Whether the provider says every authorization response carries `iss` (RFC 9207,
    /// `authorization_response_iss_parameter_supported`). The pure core accepts a response with none, so a caller that
    /// sees `true` here may refuse a response without one (slice 11b).
    pub fn iss_in_response(&self) -> bool {
        self.iss_in_response
    }

    pub(crate) fn token_target(&self) -> &Target {
        &self.token
    }

    pub(crate) fn jwks_target(&self) -> &Target {
        &self.jwks
    }
}

/// The strings of the array `name`: `None` when the member is not there, an error when it is not an array of strings.
fn words<'a>(doc: &'a Map<String, Value>, name: &str) -> Result<Option<Vec<&'a str>>, OidcError> {
    let Some(value) = doc.get(name) else {
        return Ok(None);
    };
    let malformed = || OidcError::Document(Problem::DiscoveryMalformed);
    let list = value.as_array().ok_or_else(malformed)?;
    list.iter()
        .map(|v| v.as_str().ok_or_else(malformed))
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}
