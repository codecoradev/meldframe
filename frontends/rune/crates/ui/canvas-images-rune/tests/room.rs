//! What the image host does when an answer does not come, when there is no room and when the screen is not the whole scene: an answer
//! that did not come is asked for again a few times, an image that did not fit is asked for again when there is room, what is on the
//! screen has the room before what is not, and a decoder keeps its place until its job ends. The app layer is the real one; the time
//! is a number the test moves, so no test sleeps for a retry.

use canvas_images_rune::{
    AssetState, Assets, ImageHost, MAX_ALIVE, MAX_DECODING_SOURCE_PIXELS, RETRY_DELAYS_MS,
    TOO_MANY, UNAVAILABLE, UNDECODABLE,
};
use image::{DynamicImage, ImageFormat, RgbaImage};
use meldframe_app::{Action, App, CameraOp};
use meldframe_protocol::Node;
use serde_json::{Value, json};
use std::io::Cursor;

mod wait;
use wait::wait_decoded as wait;

fn id(n: usize) -> String {
    format!("{n:064x}")
}

/// A page with `n` boxes in rows of ten, 30 apart, the i-th filled with the image `id(i)`.
fn app(n: usize) -> App {
    let mut nodes =
        vec![json!({"id": "page", "type": "frame", "x": 0, "y": 0, "w": 400, "h": 300})];
    for i in 0..n {
        nodes.push(json!({
            "id": format!("r{i}"), "type": "rect", "parentId": "page",
            "x": (i % 10) * 30, "y": (i / 10) * 30, "w": 28, "h": 28,
            "image": {"assetId": id(i), "fit": "cover"}
        }));
    }
    let nodes: Vec<Node> = serde_json::from_value(Value::Array(nodes)).expect("nodes parse");
    App::new("user:test", "test", 1, nodes, 0).expect("loads")
}

fn state(host: &ImageHost, n: usize) -> AssetState {
    host.assets().state(&id(n))
}

fn is_ready(host: &ImageHost, n: usize) -> bool {
    host.assets().is_ready(&id(n))
}

fn camera(app: &mut App, op: CameraOp) {
    drop(app.dispatch(Action::Camera { op }));
}

/// A solid PNG of `w` by `h` pixels.
fn png(w: u32, h: u32) -> Vec<u8> {
    let img =
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(w, h, image::Rgba([200, 90, 30, 255])));
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).expect("encoded");
    out.into_inner()
}

/// An IHDR chunk that claims `w` by `h` pixels, with nothing behind it: a file that passes the header and fails the decoder.
fn png_header(w: u32, h: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
    b.extend(13u32.to_be_bytes());
    b.extend(b"IHDR");
    b.extend(w.to_be_bytes());
    b.extend(h.to_be_bytes());
    b.extend([8, 6, 0, 0, 0]);
    b
}

/// Answer every ask with the file `file(i)` until nothing is asked, as the network would, and settle the decoders.
fn answer_all(app: &App, host: &ImageHost, file: impl Fn(usize) -> Vec<u8>) {
    loop {
        let asked = host.pump_at(app, 0);
        if asked.is_empty() {
            return;
        }
        for a in asked {
            let i = usize::from_str_radix(&a, 16).expect("an id of this scene");
            host.bytes(&a, file(i));
        }
        wait(host);
    }
}

#[test]
fn an_answer_that_did_not_come_is_asked_for_again_after_each_delay_and_then_stays_failed() {
    let (app, host) = (app(1), ImageHost::new());
    assert_eq!(host.pump_at(&app, 0), [id(0)]);
    let mut at = 0;
    for delay in RETRY_DELAYS_MS {
        host.failed(&id(0), UNAVAILABLE);
        assert!(matches!(state(&host, 0), AssetState::Loading), "it waits");
        assert_eq!(host.waiting(), [id(0)]);
        assert_eq!(host.next_due(), Some(at + delay));
        assert!(host.pump_at(&app, at + delay - 1).is_empty(), "not early");
        at += delay;
        assert_eq!(host.pump_at(&app, at), [id(0)], "asked again at its time");
        assert_eq!(host.next_due(), None);
    }
    // The fourth answer that does not come is the last.
    host.failed(&id(0), UNAVAILABLE);
    assert!(matches!(state(&host, 0), AssetState::Failed(c) if c == UNAVAILABLE));
    assert!(host.waiting().is_empty());
    assert_eq!(host.next_due(), None);
    assert!(host.pump_at(&app, u64::MAX / 2).is_empty(), "never again");
}

#[test]
fn what_cannot_change_is_final_at_once_and_never_asked_for_again() {
    let (app, host) = (app(4), ImageHost::new());
    assert_eq!(host.pump_at(&app, 0).len(), 4);
    host.missing(&id(0), "asset_not_found");
    host.failed(&id(1), "too_large");
    host.failed(&id(2), "empty");
    host.bytes(
        &id(3),
        b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec(),
    );
    assert!(matches!(state(&host, 0), AssetState::Missing(_)));
    for (i, code) in [(1, "too_large"), (2, "empty"), (3, "unsupported")] {
        assert!(matches!(&state(&host, i), AssetState::Failed(c) if c == code));
    }
    assert!(host.waiting().is_empty());
    assert!(host.pump_at(&app, u64::MAX / 2).is_empty());
}

#[test]
fn an_image_that_did_not_fit_is_asked_for_again_when_a_place_is_free() {
    let (mut app, host) = (app(MAX_ALIVE + 1), ImageHost::new());
    answer_all(&app, &host, |_| png(1, 1));
    assert_eq!(host.alive(), MAX_ALIVE);
    assert!(matches!(state(&host, MAX_ALIVE), AssetState::Failed(c) if c == TOO_MANY));
    assert_eq!(host.waiting(), [id(MAX_ALIVE)]);
    let late = 1_000_000;
    assert!(host.pump_at(&app, late).is_empty(), "no place is free yet");

    // The node of the first image is deleted: a place is free, and the image that did not fit is asked for.
    drop(app.dispatch(Action::Delete {
        ids: vec!["r0".into()],
    }));
    assert_eq!(host.pump_at(&app, late), [id(MAX_ALIVE)]);
    assert!(matches!(state(&host, MAX_ALIVE), AssetState::Loading));
    host.bytes(&id(MAX_ALIVE), png(1, 1));
    wait(&host);
    assert!(is_ready(&host, MAX_ALIVE));
    assert_eq!(host.alive(), MAX_ALIVE);
}

#[test]
fn a_few_large_off_screen_photographs_do_not_starve_the_ones_on_the_screen() {
    // Nine pictures of 2048 by 2048 (the limit holds seven); the canvas is 130 wide: ids 0 to 4 are on it.
    let (mut app, host) = (app(9), ImageHost::new());
    camera(&mut app, CameraOp::SetViewport { w: 130.0, h: 60.0 });
    let file = png(2048, 2048);
    answer_all(&app, &host, |_| file.clone());
    assert!((0..5).all(|i| is_ready(&host, i)), "the screen is drawn");
    assert_eq!((0..9).filter(|i| is_ready(&host, *i)).count(), 7);
    assert!(matches!(state(&host, 8), AssetState::Failed(c) if c == TOO_MANY));

    // Pan so that ids 7 and 8 are on the screen: they take the room of pictures that are off it.
    camera(
        &mut app,
        CameraOp::Pan {
            dx: -210.0,
            dy: 0.0,
        },
    );
    answer_all(&app, &host, |_| file.clone());
    assert!(is_ready(&host, 7) && is_ready(&host, 8));
    assert_eq!((0..9).filter(|i| is_ready(&host, *i)).count(), 7);
    assert!((0..9).filter(|i| !is_ready(&host, *i)).all(|i| i < 7));
}

#[test]
fn a_decoder_starts_only_while_the_pixels_being_decoded_stay_within_the_limit() {
    assert_eq!(MAX_DECODING_SOURCE_PIXELS, 24_000_000);
    // Files that claim a size and have no data fail in the decoder, which is what the test wants to see end.
    let (app, host) = (app(4), ImageHost::new());
    assert_eq!(host.pump_at(&app, 0).len(), 4);
    host.bytes(&id(0), png_header(6000, 4000));
    host.bytes(&id(1), png_header(6000, 4000));
    assert_eq!(host.decoders(), 1, "24 and 24 million pixels: one at once");
    assert_eq!(host.decoding(), 2);
    // Two of 12 million pixels fit together (on a computer, which has two decoders).
    host.bytes(&id(2), png_header(4000, 3000));
    host.bytes(&id(3), png_header(4000, 3000));
    assert_eq!(host.decoding(), 4);
    wait(&host);
    for i in 0..4 {
        assert!(matches!(&state(&host, i), AssetState::Failed(c) if c == UNDECODABLE));
    }
    assert_eq!(host.decoders(), 0);
}

#[test]
fn a_decoder_at_work_on_an_image_the_scene_dropped_keeps_its_place_until_its_job_ends() {
    let (mut app, host) = (app(2), ImageHost::new());
    assert_eq!(host.pump_at(&app, 0).len(), 2);
    host.bytes(&id(0), png(2048, 2048));
    assert_eq!(host.decoders(), 1);
    drop(app.dispatch(Action::Delete {
        ids: vec!["r0".into()],
    }));
    assert!(host.pump_at(&app, 0).is_empty());
    assert_eq!(host.alive(), 0, "the scene does not name it");
    assert_eq!(host.decoders(), 1, "the toolkit's job cannot be stopped");
    wait(&host);
    assert_eq!(host.decoders(), 0, "free when the job ends");
    assert_eq!(host.alive(), 0);
}
