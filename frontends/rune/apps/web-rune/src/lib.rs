//! The Rune front end in the browser (E8.4.1, first slice): the shell of the desktop skeleton (`meldframe-desktop`: the bar with
//! Move and Undo, the status, the canvas with its camera and overlay) built for `wasm32-unknown-unknown`. This crate adds only
//! what a page needs: the scene is a JSON file served beside the page ([`scene`]), and the element tree of the running page is
//! published for the smoke script ([`web`], wasm only).
//!
//! It holds no editor rule (U2) and no platform code of its own beyond that: the view, the state and the tree dump are the
//! desktop shell's, and the toolkit does the rest. What is not here: the connection to a server (the browser's WebSocket is
//! E8.4.2) and the layout panels. The pages for a browser or a viewport the build is not for are plain files beside the page,
//! checked before this crate's wasm is fetched (`web/support.js`, E8.4.3).

pub mod scene;
#[cfg(target_arch = "wasm32")]
mod web;
