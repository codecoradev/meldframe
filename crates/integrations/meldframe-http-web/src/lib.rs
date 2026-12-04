//! The web editor, served from the API origin (ADR-0022, slice 13b).
//!
//! The cookie of a signed-in person is `__Host-` and the `Origin` check is exact, so the editor and the API share one
//! origin. [`Site::open`] checks the directory of the build (`apps/web/dist`) and [`Site::router`] answers `GET` and `HEAD`
//! for the files in it, and nothing else. The router is meant to be the `fallback_service` of the server's router, so a
//! path that no API route took is a file or a 404 (there is no fallback to `index.html`: the editor has no client-side
//! routes, its pages are the query strings of `/`).
//!
//! Every response the router makes, and every response of a router that [`layer`] wraps, carries the headers of
//! [`Headers`]: the `Content-Security-Policy`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer` and, on
//! https, `Strict-Transport-Security`. They are set in one place, after the response is made, so no path (a 404, a 405, a
//! refused path, a range that cannot be met) can forget them.

mod headers;
mod mime;
mod path;
mod range;
mod reply;
mod serve;
mod site;

pub use headers::{CSP, Headers, layer};
pub use site::{OpenError, Site};
