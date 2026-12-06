//! The router of the sign-out routes, what they are told and the state they share.
//!
//! Both routes take `POST` and nothing else (any other method is a 405 with `Allow: POST`), and every answer says
//! `Cache-Control: no-store`. The rate limits are per client address and are the ADR's: 30 sign-outs and 60 back-channel
//! calls a minute.

use super::backchannel::backchannel;
use super::logout::logout;
use crate::signin::reply;
use crate::signin::{ConfigError, Service, SignInRoutes, Window, no_store};
use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::Request;
use axum::middleware::map_response;
use axum::response::Response;
use axum::routing::{MethodFilter, on};
use meldframe_identity::IdentityStore;
use meldframe_oidc::{MAX_REPLAY_ENTRIES, ReplaySet};
use std::sync::{Arc, Mutex};

/// The path of the sign-out route of a page.
pub const LOGOUT_PATH: &str = "/v1/session/logout";

/// The path of the route the identity provider calls.
pub const BACKCHANNEL_PATH: &str = "/v1/auth/backchannel-logout";

const MINUTE_MS: u64 = 60_000;
const HOUR_MS: u64 = 3_600_000;

/// What the sign-out routes are told. The fields are public to be changed after [`SignOutConfig::default`]; the
/// defaults are the working defaults of ADR-0022.
#[derive(Debug, Clone, Copy)]
pub struct SignOutConfig {
    /// Calls of the logout route for one client address in a minute (30).
    pub logout_per_minute: u32,
    /// Calls of the back-channel route for one client address in a minute (60).
    pub backchannel_per_minute: u32,
    /// Refused back-channel calls the auth log takes in an hour, over all addresses (100): a call that fails a rule
    /// costs nobody a signature, so what it writes is bounded here and not by the caller.
    pub refused_rows_per_hour: u32,
    /// The most `jti` the replay set holds (4,096, the most the set allows).
    pub replay_capacity: usize,
}

impl Default for SignOutConfig {
    fn default() -> Self {
        SignOutConfig {
            logout_per_minute: 30,
            backchannel_per_minute: 60,
            refused_rows_per_hour: 100,
            replay_capacity: MAX_REPLAY_ENTRIES,
        }
    }
}

/// The state both handlers share: the sign-in routes' own, the replay set and the windows.
pub(super) struct Out<S> {
    pub svc: Arc<Service<S>>,
    pub replay: Mutex<ReplaySet>,
    pub logout_window: Window,
    pub backchannel_window: Window,
    pub refused_window: Window,
}

/// The sign-out routes over the store, client, clock and log of a [`SignInRoutes`]. See the module documentation of
/// `signout`.
pub struct SignOutRoutes<S> {
    out: Arc<Out<S>>,
}

impl<S> std::fmt::Debug for SignOutRoutes<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SignOutRoutes")
    }
}

impl<S: IdentityStore + Send + 'static> SignOutRoutes<S> {
    /// The routes, or why they cannot be made: no rate and no capacity may be zero or past what the replay set takes.
    pub fn new(routes: &SignInRoutes<S>, config: SignOutConfig) -> Result<Self, ConfigError> {
        let rates = [
            config.logout_per_minute,
            config.backchannel_per_minute,
            config.refused_rows_per_hour,
        ];
        if rates.contains(&0) {
            return Err(ConfigError::Limit);
        }
        let replay =
            ReplaySet::with_capacity(config.replay_capacity).map_err(|_| ConfigError::Limit)?;
        let svc = routes.service();
        let clock = svc.config.wall_clock.clone();
        let window = |max, span| Window::new(max, span, clock.clone());
        Ok(SignOutRoutes {
            out: Arc::new(Out {
                logout_window: window(config.logout_per_minute, MINUTE_MS),
                backchannel_window: window(config.backchannel_per_minute, MINUTE_MS),
                refused_window: window(config.refused_rows_per_hour, HOUR_MS),
                replay: Mutex::new(replay),
                svc,
            }),
        })
    }

    /// The router: `POST /v1/session/logout` and `POST /v1/auth/backchannel-logout`.
    pub fn router(&self) -> Router {
        Router::new()
            .route(
                LOGOUT_PATH,
                on(MethodFilter::POST, post_logout::<S>).fallback(not_post),
            )
            .route(
                BACKCHANNEL_PATH,
                on(MethodFilter::POST, post_backchannel::<S>).fallback(not_post),
            )
            .layer(map_response(no_store))
            .with_state(self.out.clone())
    }
}

async fn post_logout<S: IdentityStore + Send + 'static>(
    State(out): State<Arc<Out<S>>>,
    req: Request<Body>,
) -> Response {
    logout(out, req).await
}

async fn post_backchannel<S: IdentityStore + Send + 'static>(
    State(out): State<Arc<Out<S>>>,
    req: Request<Body>,
) -> Response {
    backchannel(out, req).await
}

async fn not_post() -> Response {
    reply::method_not_allowed("POST")
}
