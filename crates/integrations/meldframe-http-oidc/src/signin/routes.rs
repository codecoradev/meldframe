//! The router of the sign-in routes and the one value a host builds to get it.
//!
//! The routes answer `GET` (and `POST` for the login) and nothing else: a `HEAD` is a 405, because a prefetch that
//! reached the callback would spend an attempt the person had not finished. Every answer, a 405 and a 404 of this
//! router among them, says `Cache-Control: no-store`.

use super::callback::callback;
use super::config::{ConfigError, SignInConfig};
use super::limits::Window;
use super::log::AuthLog;
use super::login::login;
use super::service::Service;
use super::session::session;
use crate::OidcClient;
use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderValue, Request, header};
use axum::middleware::map_response;
use axum::response::Response;
use axum::routing::{MethodFilter, on};
use meldframe_auth::{SessionAuthenticator, SessionLimits};
use meldframe_identity::{IdentitySessions, IdentityStore};
use std::sync::{Arc, Mutex};

/// The path of the login route.
pub const LOGIN_PATH: &str = "/v1/auth/login";

/// The path of the session route.
pub const SESSION_PATH: &str = "/v1/session";

const MINUTE_MS: u64 = 60_000;

/// The sign-in routes over a store, an OIDC client and a log. See the module documentation of `signin`.
pub struct SignInRoutes<S> {
    service: Arc<Service<S>>,
}

impl<S> std::fmt::Debug for SignInRoutes<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SignInRoutes")
    }
}

impl<S: IdentityStore + Send + 'static> SignInRoutes<S> {
    /// The routes, or why they cannot be made: the client's redirect address must be the callback of the public origin,
    /// and no rate may be zero.
    pub fn new(
        config: SignInConfig,
        client: OidcClient,
        store: Arc<Mutex<S>>,
        log: Arc<dyn AuthLog>,
    ) -> Result<Self, ConfigError> {
        config.check()?;
        if client.settings().redirect_uri != config.callback_url() {
            return Err(ConfigError::RedirectMismatch);
        }
        let lookup = IdentitySessions::new(store.clone(), config.wall_clock.clone(), config.limits);
        let mut auth = SessionAuthenticator::new(lookup, config.wall_clock.clone(), config.limits);
        if let Some(bus) = &config.bus {
            auth = auth.on_bus(bus.clone());
        }
        let window = |max, span| Window::new(max, span, config.wall_clock.clone());
        let service = Service {
            login_window: window(config.login_per_minute, MINUTE_MS),
            callback_window: window(config.callback_per_minute, MINUTE_MS),
            attempt_window: window(config.attempts_per_address, config.attempt_life_ms()),
            session_window: window(config.session_per_minute, MINUTE_MS),
            auth: Arc::new(auth),
            config,
            client,
            store,
            log,
        };
        Ok(SignInRoutes {
            service: Arc::new(service),
        })
    }

    /// The shared state of the routes, for the sign-out routes and the janitor that are built from them.
    pub(crate) fn service(&self) -> Arc<Service<S>> {
        self.service.clone()
    }

    /// The authenticator that judges the cookies these routes set. A host gives it to the routes that need a person.
    pub fn authenticator(&self) -> Arc<SessionAuthenticator<IdentitySessions<S>>> {
        self.service.auth.clone()
    }

    /// The limits the sessions of these routes live under.
    pub fn limits(&self) -> SessionLimits {
        self.service.config.limits
    }

    /// The router: the login (`GET` and `POST`), the callback (`GET`) and the session (`GET`).
    pub fn router(&self) -> Router {
        Router::new()
            .route(
                LOGIN_PATH,
                on(MethodFilter::GET, get_login::<S>).on(MethodFilter::POST, post_login::<S>),
            )
            .route(
                super::config::CALLBACK_PATH,
                on(MethodFilter::GET, get_callback::<S>),
            )
            .route(SESSION_PATH, on(MethodFilter::GET, get_session::<S>))
            .layer(map_response(no_store))
            .with_state(self.service.clone())
    }
}

async fn get_login<S: IdentityStore + Send + 'static>(
    State(s): State<Arc<Service<S>>>,
    req: Request<Body>,
) -> Response {
    login(s, req, false).await
}

async fn post_login<S: IdentityStore + Send + 'static>(
    State(s): State<Arc<Service<S>>>,
    req: Request<Body>,
) -> Response {
    login(s, req, true).await
}

async fn get_callback<S: IdentityStore + Send + 'static>(
    State(s): State<Arc<Service<S>>>,
    req: Request<Body>,
) -> Response {
    callback(s, req).await
}

async fn get_session<S: IdentityStore + Send + 'static>(
    State(s): State<Arc<Service<S>>>,
    req: Request<Body>,
) -> Response {
    session(s, req).await
}

/// `Cache-Control: no-store` on every answer that does not say something else.
pub(crate) async fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    response
}
