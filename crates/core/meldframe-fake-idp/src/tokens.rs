//! The tokens the fake signs, and where each failure switch changes them.
//!
//! One function writes every token, so a switch that is on touches all of them the same way and a token has no other
//! route to the wire.

use crate::state::{Fault, Shared};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use serde_json::{Map, Value, json};

/// The kind of a token: what its header says it is and how long it lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Access,
    Id,
    Logout,
}

/// How long a logout token lives, in seconds: under the 120 that `meldframe-oidc` allows.
const LOGOUT_LIFE: u64 = 100;

impl Shared {
    /// A signed token of `kind` over `claims` (the claims of the kind, with no `iss`, `iat`, `exp` or `jti`; the
    /// audience is the caller's, unless a switch changes it).
    pub(crate) fn mint(&self, kind: Kind, mut claims: Map<String, Value>) -> String {
        let now = self.now();
        let (jti, signer, wrong) = {
            let mut g = self.lock();
            let life = match kind {
                Kind::Logout => LOGOUT_LIFE,
                _ => self.settings.token_ttl,
            };
            let (iat, exp) = if g.has(Fault::Expired) {
                (now.saturating_sub(3600 + life), now.saturating_sub(3600))
            } else {
                let iat = now.saturating_add_signed(g.skew);
                (iat, iat + life)
            };
            claims.insert("iat".into(), json!(iat));
            claims.insert("exp".into(), json!(exp));
            let jti = match kind {
                // An ID token and an access token carry no `jti`, as Gatehouse's do (its `claims_supported` lists none).
                Kind::Id | Kind::Access => None,
                Kind::Logout if g.has(Fault::ReplayedJti) => Some("jti-replayed".to_owned()),
                _ => Some(g.random("jti-")),
            };
            (
                jti,
                g.signer,
                [
                    Fault::WrongIssuer,
                    Fault::WrongAudience,
                    Fault::WrongType,
                    Fault::BadSignature,
                ]
                .map(|f| g.has(f)),
            )
        };
        let [wrong_issuer, wrong_audience, wrong_type, bad_signature] = wrong;
        claims.insert(
            "iss".into(),
            json!(if wrong_issuer {
                WRONG_ISSUER
            } else {
                &self.issuer
            }),
        );
        if wrong_audience {
            claims.insert("aud".into(), json!("https://other.example/audience"));
        }
        if let Some(jti) = jti {
            claims.insert("jti".into(), json!(jti));
        }
        let typ = match (kind, wrong_type) {
            (Kind::Access, false) => "at+jwt",
            (Kind::Id, false) => "JWT",
            (Kind::Logout, false) => "logout+jwt",
            // The header of another kind of token: a logout token passed off as an access token or an ID token, and
            // an ID token's header on a logout token.
            (Kind::Access | Kind::Id, true) => "logout+jwt",
            (Kind::Logout, true) => "JWT",
        };
        let header = json!({"alg": "RS256", "typ": typ, "kid": signer.kid()});
        let input = format!(
            "{}.{}",
            B64.encode(header.to_string()),
            B64.encode(Value::Object(claims).to_string())
        );
        let mut signature = signer.sign(&input);
        if bad_signature {
            signature[0] ^= 0x01;
        }
        format!("{input}.{}", B64.encode(signature))
    }

    /// The access token of a grant, in the shape Gatehouse's discovery document and documentation give: a JWT whose `aud`
    /// is a list of `resource` (RFC 8707) and the provider's userinfo endpoint, the client in `azp` (no `client_id`), `sid`,
    /// `scope` as one text, and no `jti`.
    pub(crate) fn access_token(
        &self,
        client_id: &str,
        sub: &str,
        sid: &str,
        scope: &[String],
        resource: &str,
    ) -> String {
        let userinfo = format!("{}/userinfo", self.issuer.trim_end_matches('/'));
        let claims = json!({"aud": [resource, userinfo], "sub": sub, "azp": client_id, "sid": sid, "scope": scope.join(" ")});
        self.mint(Kind::Access, object(claims))
    }

    pub(crate) fn id_token(
        &self,
        client_id: &str,
        sub: &str,
        sid: &str,
        nonce: Option<&str>,
        name: Option<&str>,
    ) -> String {
        let mut claims = json!({"aud": client_id, "sub": sub, "sid": sid, "auth_time": self.now()});
        if let Some(nonce) = nonce {
            claims["nonce"] = json!(nonce);
        }
        if let Some(name) = name {
            claims["name"] = json!(name);
        }
        self.mint(Kind::Id, object(claims))
    }
}

impl Shared {
    /// A back-channel logout token (OpenID Connect Back-Channel Logout 1.0): for `client_id`, with the `sub` and the
    /// `sid` it is given (the caller gives at least one), the one `events` member, no `nonce`.
    pub(crate) fn logout_token(
        &self,
        client_id: &str,
        sub: Option<&str>,
        sid: Option<&str>,
    ) -> String {
        let mut claims = json!({"aud": client_id,
                                "events": {meldframe_oidc::BACKCHANNEL_LOGOUT_EVENT: {}}});
        for (name, value) in [("sub", sub), ("sid", sid)] {
            if let Some(value) = value {
                claims[name] = json!(value);
            }
        }
        self.mint(Kind::Logout, object(claims))
    }
}

pub(crate) const WRONG_ISSUER: &str = "https://impostor.example";

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}
