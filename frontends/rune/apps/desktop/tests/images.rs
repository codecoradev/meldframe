//! The images of the canvas through the editor root's window: a node with an image fill makes the shell ask for the asset, the bytes
//! that come back are decoded within the host's limits and the canvas then draws the image, and a missing, refused or undecodable
//! file leaves the node's fill. The network half stands in as a test does everywhere in this directory: the asks are read from the host
//! and the answers handed to `State::asset_arrived`; what the real server and the real fetch do is `net.rs` (native, with a server
//! binary) and the browser scripts of `apps/web-rune/scripts`.

use meldframe_app::Action;
use meldframe_net_core::Fetched;
use meldframe_protocol::Node;
use serde_json::json;
use std::time::{Duration, Instant};

#[allow(dead_code)]
mod common;
use common::design::*;

const ASSET: &str = "5555555555555555555555555555555555555555555555555555555555555555";

fn file() -> Vec<Node> {
    serde_json::from_value(json!([
        {"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560},
        {"id": "r1", "type": "rect", "name": "Box", "parentId": "root", "x": 10, "y": 20, "w": 100, "h": 50, "fill": "#cc3333",
         "image": {"assetId": ASSET, "fit": "cover"}}
    ]))
    .expect("the nodes parse")
}

fn has(rt: &Rt, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key))
}

/// Frames until `done` says so: the decoders work on threads of their own and ask the window for a frame.
fn frames_until(rt: &mut Rt, what: &str, done: impl Fn(&Rt) -> bool) {
    let until = Instant::now() + Duration::from_secs(60);
    while !done(rt) {
        assert!(Instant::now() < until, "{what}");
        std::thread::sleep(Duration::from_millis(5));
        rt.frame(0.0);
    }
}

fn answer(rt: &mut Rt, fetched: Fetched) {
    rt.update(|s, _| {
        let _ = s.asset_arrived(ASSET, fetched);
    });
    rt.frame(0.0);
}

fn open() -> Rt {
    let mut rt = window_with(file(), &["r1"]);
    rt.frame(0.0);
    rt
}

#[test]
fn a_node_with_an_image_fill_makes_the_shell_ask_for_the_asset_once() {
    let mut rt = open();
    assert_eq!(rt.state.images().asked(), [ASSET]);
    for _ in 0..3 {
        rt.frame(0.0);
    }
    assert_eq!(rt.state.images().asked(), [ASSET], "asked once");
    assert!(
        !has(&rt, "box-r1"),
        "the fill is drawn until the bytes come"
    );
}

#[test]
fn the_bytes_that_come_back_are_decoded_and_the_canvas_draws_the_image() {
    let mut rt = open();
    answer(&mut rt, Fetched::Bytes(png_bytes(8, 4)));
    frames_until(&mut rt, "the image was not drawn", |rt| has(rt, "image-r1"));
    assert!(has(&rt, "box-r1"), "the image sits in the body of the box");
    assert!(rt.state.images().asked().is_empty());
}

#[test]
fn a_missing_asset_and_a_hostile_file_leave_the_fill() {
    let hostile = [
        ("missing", Fetched::Missing),
        ("unavailable", Fetched::Failed("unavailable")),
        ("too large", Fetched::Failed("too_large")),
        (
            "html",
            Fetched::Bytes(b"<script>alert(1)</script>".to_vec()),
        ),
        (
            "svg",
            Fetched::Bytes(b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec()),
        ),
        ("png bomb header", {
            let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
            b.extend(13u32.to_be_bytes());
            b.extend(b"IHDR");
            b.extend(60_000u32.to_be_bytes());
            b.extend(60_000u32.to_be_bytes());
            b.extend([8, 6, 0, 0, 0]);
            Fetched::Bytes(b)
        }),
    ];
    for (name, fetched) in hostile {
        let mut rt = open();
        answer(&mut rt, fetched);
        for _ in 0..3 {
            rt.frame(0.0);
        }
        assert!(!has(&rt, "image-r1"), "{name}: no image is drawn");
        assert!(!has(&rt, "box-r1"), "{name}: the node keeps its flat fill");
        assert!(
            rt.state.app().state().selection == ["r1"],
            "{name}: the file is untouched"
        );
    }
}

#[test]
fn a_file_that_decodes_to_nothing_is_undecodable_and_the_fill_stays() {
    let mut rt = open();
    let good = png_bytes(64, 64);
    answer(&mut rt, Fetched::Bytes(good[..good.len() / 2].to_vec()));
    for _ in 0..200 {
        std::thread::sleep(Duration::from_millis(5));
        rt.frame(0.0);
        if rt.state.images().alive() == 0 && rt.state.images().decoding() == 0 {
            break;
        }
    }
    assert!(!has(&rt, "image-r1"));
    assert_eq!(rt.state.images().alive(), 0);
}

#[test]
fn a_node_that_loses_its_image_lets_the_decoded_one_go() {
    let mut rt = open();
    answer(&mut rt, Fetched::Bytes(png_bytes(8, 4)));
    frames_until(&mut rt, "the image was not drawn", |rt| has(rt, "image-r1"));
    assert_eq!(rt.state.images().alive(), 1);
    rt.update(|s, _| {
        s.act(Action::Delete {
            ids: vec!["r1".into()],
        })
    });
    rt.frame(0.0);
    rt.frame(0.0);
    assert_eq!(rt.state.images().alive(), 0, "nothing names the image now");
    assert!(!has(&rt, "image-r1"));
}

/// The shell's clock for the retry test: a number the test moves.
static NOW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1_000_000);

fn now() -> u64 {
    NOW.load(std::sync::atomic::Ordering::SeqCst)
}

#[test]
fn an_answer_that_did_not_come_is_asked_for_again_when_the_shells_clock_says_so() {
    // The host and the network half name the same code, so a failed fetch is the one the host asks for again.
    assert_eq!(
        canvas_images_rune::UNAVAILABLE,
        meldframe_net_core::UNAVAILABLE
    );
    let mut rt = open();
    rt.update(|s, _| s.set_clock(now));
    rt.frame(0.0);
    assert_eq!(rt.state.images().asked(), [ASSET]);
    answer(&mut rt, Fetched::Failed(meldframe_net_core::UNAVAILABLE));
    rt.frame(0.0);
    assert!(rt.state.images().asked().is_empty(), "it waits");
    assert_eq!(rt.state.images().waiting(), [ASSET]);
    assert!(rt.state.images().next_due().is_some());

    NOW.fetch_add(
        canvas_images_rune::RETRY_DELAYS_MS[0] - 1,
        std::sync::atomic::Ordering::SeqCst,
    );
    rt.frame(0.0);
    assert!(rt.state.images().asked().is_empty(), "not before its time");
    NOW.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    rt.frame(0.0);
    assert_eq!(rt.state.images().asked(), [ASSET], "asked again");
    answer(&mut rt, Fetched::Bytes(png_bytes(8, 4)));
    frames_until(&mut rt, "the image was not drawn", |rt| has(rt, "image-r1"));
}
