//! What the scene does while the image host works on the screen's images: the last try of an answer that did not come is drawn, and a
//! pan builds no scene while what is on the screen is asked for first. The host's own rules (retry, room, decoders) are
//! `canvas-images-rune/tests/room.rs`, on the app layer alone.

use canvas_images_rune::{ImageHost, MAX_ALIVE, RETRY_DELAYS_MS, UNAVAILABLE};
use canvas_ui_rune::{AssetState, Assets};
use meldframe_app::{Action, CameraOp};
use rune::Runtime;
use serde_json::{Value, json};
use std::rc::Rc;

#[allow(dead_code)]
mod common;
#[path = "../../../ui/canvas-images-rune/tests/wait/mod.rs"]
mod wait;
use common::{Mini, act, mini, runtime};
use wait::wait_decoded as wait;

fn id(n: usize) -> String {
    format!("{n:064x}")
}

/// A page with `n` boxes in rows of ten, 30 apart, the i-th filled with the image `id(i)`.
fn scene(n: usize) -> String {
    let mut nodes =
        vec![json!({"id": "page", "type": "frame", "x": 0, "y": 0, "w": 400, "h": 300})];
    for i in 0..n {
        nodes.push(json!({
            "id": format!("r{i}"), "type": "rect", "parentId": "page",
            "x": (i % 10) * 30, "y": (i / 10) * 30, "w": 28, "h": 28,
            "image": {"assetId": id(i), "fit": "cover"}
        }));
    }
    Value::Array(nodes).to_string()
}

fn window(n: usize) -> (Runtime<Mini>, Rc<ImageHost>) {
    let host = Rc::new(ImageHost::new());
    let rt = runtime(mini(&scene(n), host.assets()));
    (rt, host)
}

fn pump(rt: &Runtime<Mini>, host: &ImageHost, now: u64) -> Vec<String> {
    host.pump_at(&rt.state.app, now)
}

fn state(host: &ImageHost, n: usize) -> AssetState {
    host.assets().state(&id(n))
}

fn is_ready(host: &ImageHost, n: usize) -> bool {
    host.assets().is_ready(&id(n))
}

/// A solid PNG of `w` by `h` pixels.
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().expect("header");
        writer
            .write_image_data(&vec![200u8; (w * h) as usize])
            .expect("data");
    }
    out
}

fn camera(rt: &mut Runtime<Mini>, op: CameraOp) {
    act(rt, vec![Action::Camera { op }]);
}

/// Answer every ask with the file `file(i)` until nothing is asked, as the network would, and settle the decoders.
fn answer_all(rt: &Runtime<Mini>, host: &ImageHost, now: u64, file: impl Fn(usize) -> Vec<u8>) {
    loop {
        let asked = pump(rt, host, now);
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
fn the_last_try_may_get_its_answer_and_the_image_is_drawn() {
    let (mut rt, host) = window(1);
    let mut at = 0;
    assert_eq!(pump(&rt, &host, at), [id(0)]);
    for delay in RETRY_DELAYS_MS {
        host.failed(&id(0), UNAVAILABLE);
        at += delay;
        assert_eq!(pump(&rt, &host, at), [id(0)]);
    }
    host.bytes(&id(0), png(4, 4));
    wait(&host);
    assert!(is_ready(&host, 0));
    act(&mut rt, vec![]);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some("image-r0"))
    );
}

#[test]
fn what_is_on_the_screen_is_asked_for_first_and_takes_the_room_of_what_is_not() {
    // 70 images in rows of ten; the canvas shows one row. Home camera: the first row.
    let n = 70;
    let (mut rt, host) = window(n);
    camera(&mut rt, CameraOp::SetViewport { w: 400.0, h: 30.0 });
    let first = pump(&rt, &host, 0);
    assert_eq!(
        first,
        [id(0), id(1), id(2), id(3)],
        "the first row, in order"
    );
    for a in &first {
        host.bytes(a, png(1, 1));
    }
    wait(&host);
    answer_all(&rt, &host, 0, |_| png(1, 1));
    // The limit is reached by what was asked for, the first row among it; the rest wait, seen and off the screen.
    assert_eq!(host.alive(), MAX_ALIVE);
    assert!((0..10).all(|i| is_ready(&host, i)));
    let waiting = host.waiting();
    assert!(!waiting.is_empty() && waiting.iter().all(|w| w >= &id(MAX_ALIVE)));

    // Pan to the last row. A pan builds no scene and asks nothing by itself that arrives before the answers: the scene is built
    // again only when an image arrives or is let go.
    act(&mut rt, vec![]);
    let builds = rt.state.shape.builds();
    camera(
        &mut rt,
        CameraOp::Pan {
            dx: 0.0,
            dy: -180.0,
        },
    );
    assert_eq!(rt.state.shape.builds(), builds, "a pan builds no scene");
    let asked = pump(&rt, &host, 0);
    assert!(
        !asked.is_empty() && asked.iter().all(|a| *a >= id(MAX_ALIVE)),
        "the images of the last row that were out are asked for first: {asked:?}"
    );
    assert_eq!(rt.state.shape.builds(), builds, "asking builds no scene");
    for a in asked {
        let i = usize::from_str_radix(&a, 16).expect("an id of this scene");
        host.bytes(&a, png(1, 1));
        assert!(
            matches!(state(&host, i), AssetState::Loading),
            "{i} is being decoded: {:?}",
            state(&host, i)
        );
    }
    wait(&host);
    answer_all(&rt, &host, 0, |_| png(1, 1));
    assert!(
        (60..70).all(|i| is_ready(&host, i)),
        "every image on the screen is drawn: {:?}",
        (60..70).map(|i| is_ready(&host, i)).collect::<Vec<_>>()
    );
    assert!(host.alive() <= MAX_ALIVE);
    let let_go = (0..60).filter(|i| !is_ready(&host, *i)).count();
    assert!(let_go >= 6, "images off the screen made the room: {let_go}");
    act(&mut rt, vec![]);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some("image-r65")),
        "the scene draws the image that took the room"
    );

    // Back to the first row: what was let go is wanted again, and is asked for once it is on the screen.
    camera(&mut rt, CameraOp::Pan { dx: 0.0, dy: 180.0 });
    answer_all(&rt, &host, 0, |_| png(1, 1));
    assert!((0..10).all(|i| is_ready(&host, i)), "the first row is back");
    assert!(host.alive() <= MAX_ALIVE);
}
