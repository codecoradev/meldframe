//! The Rune front end in the browser (E8.4.1, first slice): the shell of the desktop skeleton (`meldframe-desktop`: the bar with
//! Move and Undo, the status, the canvas with its camera and overlay) built for `wasm32-unknown-unknown`. This crate adds only
//! what a page needs: the scene is a JSON file served beside the page ([`scene`]), and the element tree of the running page is
//! published for the smoke script ([`web`], wasm only).
//!
//! It holds no editor rule (U2) and no platform code of its own beyond that: the view, the state and the tree dump are the
//! desktop shell's, and the toolkit does the rest.
//!
//! A page opens in one of two ways: on a scene file served beside it ([`scene`]), or on a file of the server it came from
//! ([`target`], and `open_live` in [`web`]): the network half is the browser's `fetch` and `WebSocket` (`meldframe-net-web`),
//! every path is relative to the page's origin, and the page holds no token. What is not here: the layout panels and the
//! unsupported-browser pages (E8.4.3).

pub mod scene;
pub mod target;
#[cfg(target_arch = "wasm32")]
mod web;
