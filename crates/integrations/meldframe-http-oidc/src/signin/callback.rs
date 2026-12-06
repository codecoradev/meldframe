//! `GET /v1/auth/callback`: the provider sends the browser back; the person is signed in or sent to the page with a
//! `login_error` (ADR-0022, "How a person signs in").
//!
//! The order is the point. The query is read strictly first (a duplicate or an over-long value is refused before
//! anything reads one). The attempt is then taken from the store in one delete-and-read, so a callback that is replayed,
//! or raced by a second one, finds nothing. The pure core compares the state, the issuer and the age; only then is the
//! provider called, with the verifier of the attempt. A session is made only after the provider's answer held every rule
//! and the person is admitted, and the session the browser had before is ended only then. Whatever the outcome the login
//! cookie is cleared. A refusal says one of the eight codes and nothing else.

use super::cookies;
use super::entropy::draw;
use super::query::{self, Callback};
use super::reply::{self, LoginError};
use super::service::Service;
use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, Request};
use axum::response::Response;
use meldframe_identity::{
    AttemptName, IdentityError, IdentityStore, LoginAttempt, NewIds, NewSession, SessionSecret,
    SignIn, Subject,
};
use meldframe_identity_pg::{EventKind, NewEvent};
use meldframe_oidc::{Attempt, Returned};
use std::sync::Arc;

/// The callback route.
pub(crate) async fn callback<S: IdentityStore + Send + 'static>(
    svc: Arc<Service<S>>,
    req: Request<Body>,
) -> Response {
    if let Err(refusal) = svc.gate(&svc.callback_window, &req, "GET") {
        return *refusal;
    }
    let clear = cookies::login_clear(&svc.config.public_origin);
    let login_cookie = cookies::read(req.headers(), svc.config.public_origin.login_cookie());
    let answer = match query::callback(req.uri().query()) {
        Err(code) => Err(code),
        Ok(returned) => run(&svc, req.headers(), login_cookie, returned).await,
    };
    match answer {
        Ok((to, session)) => reply::redirect(&to, [session, clear]),
        Err(code) => reply::failed(code, [clear]),
    }
}

/// The outcome of a callback that read: where to go and the session cookie, or the code of the refusal.
type Outcome = Result<(String, HeaderValue), LoginError>;

async fn run<S: IdentityStore + Send + 'static>(
    svc: &Service<S>,
    headers: &HeaderMap,
    login_cookie: Option<&str>,
    returned: Callback,
) -> Outcome {
    let cookie = login_cookie.ok_or(LoginError::Expired)?;
    let name = AttemptName::of(cookie);
    let record = svc
        .with_store(move |s| s.take_login(&name))
        .await
        .map_err(|_| LoginError::Unavailable)?
        .ok_or(LoginError::Expired)?;
    if let Some(error) = returned.error.as_deref() {
        return Err(query::provider_error(error));
    }
    let state = returned.state.as_deref().ok_or(LoginError::State)?;
    let code = returned.code.as_deref().ok_or(LoginError::Exchange)?;
    let attempt = restore(&record)?;
    check_issuer(svc, returned.iss.as_deref()).await?;
    let issuer = svc.client.settings().issuer.clone();
    let returned_to = Returned {
        state,
        iss: returned.iss.as_deref(),
    };
    let redeemed = attempt
        .finish(returned_to, &issuer, svc.now_secs())
        .map_err(|e| LoginError::parse(e.login_error()).unwrap_or(LoginError::State))?;
    let timeout = svc.config.callback_timeout;
    let signed = tokio::time::timeout(timeout, svc.client.sign_in(code, &redeemed))
        .await
        .map_err(|_| LoginError::Unavailable)?
        .map_err(|e| LoginError::of_client(&e))?;
    let subject = Subject::new(&issuer, signed.subject()).map_err(|_| LoginError::Token)?;
    let admitted = admit(svc, subject, signed.name().unwrap_or("")).await?;
    // The person is in: the session the browser had before ends now, and not before.
    let _ = svc
        .end_session_of(svc.session_cookie(headers), "replaced_by_sign_in")
        .await;
    let cookie = start(svc, &admitted, signed.sid()).await?;
    Ok((record.return_to().as_str().to_owned(), cookie))
}

/// The attempt the store kept, as the pure core reads it. A record that does not read is the store's fault.
fn restore(record: &LoginAttempt) -> Result<Attempt, LoginError> {
    Attempt::restore(
        record.state(),
        record.nonce(),
        record.verifier(),
        record.created_ms() / 1000,
    )
    .map_err(|_| LoginError::Unavailable)
}

/// A response with no `iss` is refused where one is required: by the setting, and wherever the provider's discovery
/// document says it sends one (RFC 9207).
async fn check_issuer<S: IdentityStore + Send + 'static>(
    svc: &Service<S>,
    iss: Option<&str>,
) -> Result<(), LoginError> {
    if iss.is_some() && !svc.config.require_iss {
        return Ok(());
    }
    let discovery = svc
        .client
        .discovery()
        .await
        .map_err(|e| LoginError::of_client(&e))?;
    if iss.is_none() && (svc.config.require_iss || discovery.iss_in_response()) {
        return Err(LoginError::Issuer);
    }
    Ok(())
}

/// Who the store made of the subject: the person and the workspace, or the refusal (recorded in the auth log).
async fn admit<S: IdentityStore + Send + 'static>(
    svc: &Service<S>,
    subject: Subject,
    name: &str,
) -> Result<meldframe_identity::SignedIn, LoginError> {
    let ids = draw::<26>(svc.config.entropy.as_ref()).map_err(|_| LoginError::Unavailable)?;
    let claim = SignIn::new(
        subject.clone(),
        name,
        NewIds::from_entropy(&ids),
        svc.config.signup,
    );
    match svc.with_store(move |s| s.sign_in(claim)).await {
        Ok(signed) => {
            let code = if signed.created {
                "signed_up"
            } else {
                "signed_in"
            };
            let event = NewEvent::new(EventKind::SignIn, code).map(|e| {
                e.of_person(&signed.person.id)
                    .in_workspace(&signed.workspace)
            });
            svc.record(event).await;
            Ok(signed)
        }
        Err(refused) => {
            let code = match refused {
                IdentityError::SignupClosed => "signup_closed",
                IdentityError::PeopleFull => "people_full",
                IdentityError::Disabled => "person_disabled",
                _ => return Err(LoginError::Unavailable),
            };
            svc.record(NewEvent::refused(&subject, code)).await;
            Err(LoginError::SignupClosed)
        }
    }
}

/// Begins the session of the person and returns its cookie. The sessions the store evicted for the person's eleventh
/// are revoked in the authenticator, so that they stop at once.
async fn start<S: IdentityStore + Send + 'static>(
    svc: &Service<S>,
    signed: &meldframe_identity::SignedIn,
    sid: Option<&str>,
) -> Result<HeaderValue, LoginError> {
    let entropy = draw::<32>(svc.config.entropy.as_ref()).map_err(|_| LoginError::Unavailable)?;
    let secret = SessionSecret::from_entropy(&entropy).map_err(|_| LoginError::Unavailable)?;
    // A provider's session id that breaks a text rule is dropped, not refused: a logout of this person still finds
    // the session by the subject (fail closed, ADR-0022), which ends more and never less.
    let sid = sid.filter(|s| {
        meldframe_text::plain(s, meldframe_identity::MAX_SID, meldframe_identity::MAX_SID).is_ok()
    });
    let new = NewSession::new(
        secret.name(),
        signed.person.id.clone(),
        signed.workspace.clone(),
        sid,
    )
    .map_err(|_| LoginError::Unavailable)?;
    let (now, limits) = (svc.now_ms(), svc.config.limits);
    let started = svc
        .with_store(move |s| s.start_session(new, now, &limits))
        .await
        .map_err(|e| match e {
            IdentityError::Disabled => LoginError::SignupClosed,
            _ => LoginError::Unavailable,
        })?;
    for evicted in &started.evicted {
        svc.auth.revoke(&evicted.session_ref());
    }
    Ok(cookies::session_set(
        &svc.config.public_origin,
        secret.cookie(),
        limits.absolute_ms / 1000,
    ))
}
