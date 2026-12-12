//! The Rune front end in the browser (E8.4.1, first slice): the shell of the desktop skeleton (`meldframe-desktop`: the bar with
//! Move and Undo, the status, the canvas with its camera and overlay) built for `wasm32-unknown-unknown`. This crate adds only
//! what a page needs: the scene is a JSON file served beside the page ([`scene`]), and the element tree of the running page is
//! published for the smoke script ([`web`], wasm only).
//!
//! It holds no editor rule (U2) and no platform code of its own beyond that: the view, the state and the tree dump are the
//! desktop shell's, and the toolkit does the rest. E8.4.2 slice 3 adds the live page: [`live`] starts the shell on the page's
//! own origin over `meldframe-net-web`, so the same spec drives the desktop window and the browser (`spec`). What is not
//! here: the layout panels. The pages for a browser or a viewport the build is not for are plain files beside the page,
//! checked before this crate's wasm is fetched (`web/support.js`, E8.4.3).
//!
//! A link someone activated goes through the app layer's link rule before the page moves or a tab opens ([`bridge`]): the bridge
//! holds the words of the browser's refusals and nothing that decides.

pub mod bridge;
pub mod export_io;
#[cfg(target_arch = "wasm32")]
mod intake;
#[cfg(target_arch = "wasm32")]
mod io;
mod live;
mod poll;
pub mod scene;
#[cfg(target_arch = "wasm32")]
mod web;
