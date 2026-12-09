//! The one authenticator the assembly gives the server: each credential goes to the authenticator that reads it, and a
//! development token is known only when the host handed in its table.

use meldframe_auth::{AuthError, Authenticator, Credential, DevTokens};
use meldframe_fake_idp::{Client, FakeIdp, Settings as FakeSettings};
use meldframe_host::approvals::{AnswerError, Approval, ApprovalState, DecideError};
use meldframe_http_approvals::Approver;
use meldframe_identity_wire::{Config, Options, Wired, wire_memory};
use meldframe_principal::{Kind, PersonRef};
use std::collections::BTreeMap;
use std::sync::Arc;

const DEV: &str = "0123456789abcdef-dev-token";

struct Nobody;

impl Approver for Nobody {
    fn pending(&self, _: PersonRef<'_>) -> Vec<Approval> {
        Vec::new()
    }
    fn decide(&self, _: PersonRef<'_>, id: &str, _: bool) -> Result<ApprovalState, AnswerError> {
        Err(AnswerError::Decide(DecideError::Unknown {
            id: id.to_owned(),
        }))
    }
    fn deny_open_of(&self, _: &str, _: &str) -> usize {
        0
    }
}

async fn wired(dev: bool) -> (Wired, FakeIdp) {
    let origin = "http://127.0.0.1:8080";
    let idp = FakeIdp::start(FakeSettings::new(vec![
        Client::confidential("web", "a-secret-of-the-test-web-client")
            .redirect(&format!("{origin}/v1/auth/callback")),
    ]))
    .await
    .expect("the fake starts");
    let vars: BTreeMap<&str, String> = BTreeMap::from([
        ("MELDFRAME_PUBLIC_ORIGIN", origin.to_owned()),
        ("MELDFRAME_OIDC_ISSUER", idp.issuer().to_owned()),
        ("MELDFRAME_OIDC_CLIENT_ID", "web".to_owned()),
        (
            "MELDFRAME_OIDC_CLIENT_SECRET",
            "a-secret-of-the-test-web-client".to_owned(),
        ),
    ]);
    let config = Config::from_lookup(|n| vars.get(n).cloned(), |_| Err(()))
        .unwrap()
        .unwrap();
    let options = Options {
        dev: dev.then(|| {
            let table = DevTokens::parse(&format!("{DEV}:ws_dev:agent:dev")).unwrap();
            Arc::new(table) as Arc<dyn Authenticator>
        }),
    };
    (wire_memory(config, Arc::new(Nobody), options).unwrap(), idp)
}

#[tokio::test]
async fn a_development_token_is_known_only_where_the_host_gave_the_table() {
    let (with, _idp) = wired(true).await;
    let who = with
        .authenticator()
        .authenticate(Credential::bearer(DEV))
        .await
        .expect("the development token is a principal");
    assert_eq!(who.principal().kind(), Kind::Agent);

    let (without, _idp) = wired(false).await;
    let refused = without
        .authenticator()
        .authenticate(Credential::bearer(DEV))
        .await;
    assert!(
        matches!(refused, Err(AuthError::Unauthenticated)),
        "a release build knows no development token: {refused:?}"
    );
}

#[tokio::test]
async fn a_cookie_is_a_session_and_never_a_development_token() {
    let (w, _idp) = wired(true).await;
    // The value of a development token sent as a cookie is a session name nobody holds.
    let refused = w
        .authenticator()
        .authenticate(Credential::cookie(DEV))
        .await;
    assert!(
        matches!(refused, Err(AuthError::Unauthenticated)),
        "{refused:?}"
    );
}

#[tokio::test]
async fn a_bearer_token_that_is_not_in_the_table_is_judged_as_an_access_token() {
    let (w, _idp) = wired(true).await;
    // Not a token any key set signed: refused as unauthenticated, not let in and not an outage.
    let refused = w
        .authenticator()
        .authenticate(Credential::bearer("not.a.token-of-this-provider"))
        .await;
    assert!(
        matches!(refused, Err(AuthError::Unauthenticated)),
        "{refused:?}"
    );
}

#[tokio::test]
async fn the_assembly_says_where_it_is_served_and_what_its_resource_is() {
    let (w, _idp) = wired(false).await;
    assert_eq!(w.origin().as_str(), "http://127.0.0.1:8080");
    assert_eq!(
        w.protected().resource().as_str(),
        "http://127.0.0.1:8080/mcp"
    );
    assert!(w.authenticator().revocations().is_some());
}
