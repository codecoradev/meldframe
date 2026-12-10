//! The host half of the images (`ImageHost`): the asks it makes for the assets a scene names, what it does with the bytes that come
//! back (decoded and settled, or refused and left as the node's fill), and the limits it holds every file to. The painter's own
//! half (what a ready image is drawn as) is `rich_tree.rs` and `rich_pixels.rs`; the shell's is `apps/desktop/tests/images.rs`.

use canvas_images_rune::{
    DECODE_SIDE, ImageHost, MAX_ALIVE, MAX_ALIVE_PIXELS, MAX_IN_FLIGHT, TOO_MANY, UNDECODABLE,
};
use canvas_ui_rune::{AssetState, Assets};
use meldframe_app::Action;
use rune::Runtime;
use serde_json::{Value, json};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[allow(dead_code)]
mod common;
#[path = "../../../ui/canvas-images-rune/tests/wait/mod.rs"]
mod wait;
use common::{Mini, act, mini, runtime};
use wait::wait_decoded as wait;

/// The id of the n-th asset of a scene.
fn id(n: usize) -> String {
    format!("{n:064x}")
}

/// A page with `n` rectangles, the i-th filled with the image `id(i)`.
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

fn pump(rt: &Runtime<Mini>, host: &ImageHost) -> Vec<String> {
    host.pump(&rt.state.app)
}

fn state(host: &ImageHost, n: usize) -> AssetState {
    host.assets().state(&id(n))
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

fn element(rt: &Runtime<Mini>, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key))
}

#[test]
fn the_scene_asks_for_each_image_once_and_a_decoded_image_is_drawn_without_rebuilding_for_the_camera()
 {
    let (mut rt, host) = window(2);
    let mut asked = pump(&rt, &host);
    asked.sort();
    assert_eq!(asked, [id(0), id(1)]);
    assert!(pump(&rt, &host).is_empty(), "each is asked for once");
    assert!(
        !element(&rt, "image-r0"),
        "nothing is drawn before the bytes"
    );

    host.bytes(&id(0), png(4, 2));
    wait(&host);
    let AssetState::Ready(pixels) = state(&host, 0) else {
        panic!("decoded: {:?}", state(&host, 0));
    };
    assert_eq!(pixels.size(), (4, 2));
    act(&mut rt, vec![]);
    assert!(element(&rt, "image-r0"), "the decoded image is an element");
    assert!(
        !element(&rt, "image-r1"),
        "the other one is still asked for"
    );
    assert!(matches!(state(&host, 1), AssetState::Loading));

    // A pan changes no scene and no asset: nothing is built and nothing is asked.
    let builds = rt.state.shape.builds();
    act(
        &mut rt,
        vec![Action::Camera {
            op: meldframe_app::CameraOp::Pan { dx: 20.0, dy: 5.0 },
        }],
    );
    assert_eq!(rt.state.shape.builds(), builds);
    assert!(pump(&rt, &host).is_empty());
    assert_eq!(
        rt.state.shape.builds(),
        builds,
        "a pump of an unchanged scene builds nothing"
    );
}

#[test]
fn a_missing_and_a_failed_answer_leave_the_fill_and_an_answer_nobody_asked_for_is_dropped() {
    let (mut rt, host) = window(3);
    assert_eq!(pump(&rt, &host).len(), 3);
    host.missing(&id(0), "asset_not_found");
    host.failed(&id(1), "unavailable");
    host.bytes(&id(9), png(2, 2));
    assert!(matches!(state(&host, 0), AssetState::Missing(c) if c == "asset_not_found"));
    assert!(matches!(state(&host, 1), AssetState::Failed(c) if c == "unavailable"));
    assert!(
        matches!(state(&host, 9), AssetState::Loading),
        "bytes nobody asked for settle nothing"
    );
    assert_eq!(host.alive(), 0);
    act(&mut rt, vec![]);
    assert!(!element(&rt, "image-r0") && !element(&rt, "image-r1"));
}

/// An IHDR chunk that claims `w` by `h` pixels, with nothing behind it.
fn png_header(w: u32, h: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
    b.extend(13u32.to_be_bytes());
    b.extend(b"IHDR");
    b.extend(w.to_be_bytes());
    b.extend(h.to_be_bytes());
    b.extend([8, 6, 0, 0, 0]);
    b
}

#[test]
fn a_file_that_is_not_one_of_the_four_formats_or_claims_too_much_is_refused_before_a_decoder_sees_it()
 {
    let jpeg_no_frame = {
        // SOI, then a comment segment, then the start of the scan: no frame header.
        let mut b = vec![
            0xFF, 0xD8, 0xFF, 0xFE, 0x00, 0x04, b'h', b'i', 0xFF, 0xDA, 0x00, 0x02,
        ];
        b.extend([0; 8]);
        b
    };
    let gif_huge = {
        let mut b = b"GIF89a".to_vec();
        b.extend(65535u16.to_le_bytes());
        b.extend(65535u16.to_le_bytes());
        b.extend([0; 8]);
        b
    };
    let webp_cut = b"RIFF\x04\0\0\0WEBPVP8 ".to_vec();
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("empty", Vec::new(), "unsupported"),
        (
            "html",
            b"<!doctype html><script>alert(1)</script>".to_vec(),
            "unsupported",
        ),
        (
            "svg",
            b"<svg xmlns='http://www.w3.org/2000/svg' width='9999' height='9999'/>".to_vec(),
            "unsupported",
        ),
        (
            "bmp",
            b"BM\x36\0\0\0\0\0\0\0\x36\0\0\0".to_vec(),
            "unsupported",
        ),
        ("png magic only", b"\x89PNG\r\n\x1a\n".to_vec(), "corrupt"),
        (
            "png with no header chunk",
            {
                let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
                b.extend([0, 0, 0, 13]);
                b.extend(b"IDAT");
                b.extend([0; 16]);
                b
            },
            "corrupt",
        ),
        ("png of no width", png_header(0, 10), "corrupt"),
        ("png of no height", png_header(10, 0), "corrupt"),
        (
            "png 20000 by 20000",
            png_header(20_000, 20_000),
            "image_too_big",
        ),
        ("png 8193 by 1", png_header(8193, 1), "image_too_big"),
        ("png 8000 by 4000", png_header(8000, 4000), "image_too_big"),
        (
            "png 4 billion by 4 billion",
            png_header(u32::MAX, u32::MAX),
            "image_too_big",
        ),
        ("jpeg with no frame header", jpeg_no_frame, "corrupt"),
        ("gif 65535 by 65535", gif_huge, "image_too_big"),
        ("webp cut short", webp_cut, "corrupt"),
        (
            "a riff that is not webp",
            b"RIFF\x04\0\0\0WAVEfmt ".to_vec(),
            "unsupported",
        ),
    ];
    let (rt, host) = window(cases.len());
    let mut asked: std::collections::VecDeque<String> = pump(&rt, &host).into();
    assert_eq!(asked.len(), MAX_IN_FLIGHT);
    for (i, (name, bytes, code)) in cases.into_iter().enumerate() {
        // The host asks a few at a time: the one this case is for is asked for after the earlier ones were answered.
        if asked.is_empty() {
            asked.extend(pump(&rt, &host));
        }
        assert_eq!(asked.pop_front(), Some(id(i)), "{name}");
        host.bytes(&id(i), bytes);
        assert!(
            matches!(&state(&host, i), AssetState::Failed(c) if c == code),
            "{name}: {:?}",
            state(&host, i)
        );
    }
    assert_eq!(host.alive(), 0, "no refused file was handed to a decoder");
}

#[test]
fn a_good_header_over_bad_data_is_undecodable_and_keeps_the_fill() {
    let good = png(64, 64);
    let mut garbage = good[..33].to_vec();
    garbage.extend((0..400).map(|i| (i * 7 % 251) as u8));
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("truncated", good[..good.len() / 2].to_vec()),
        ("header and garbage", garbage),
        ("header only", good[..33].to_vec()),
    ];
    let (mut rt, host) = window(cases.len());
    assert_eq!(pump(&rt, &host).len(), cases.len());
    for (i, (_, bytes)) in cases.iter().enumerate() {
        host.bytes(&id(i), bytes.clone());
    }
    wait(&host);
    for (i, (name, _)) in cases.iter().enumerate() {
        assert!(
            matches!(&state(&host, i), AssetState::Failed(c) if c == UNDECODABLE),
            "{name}: {:?}",
            state(&host, i)
        );
    }
    assert_eq!(host.alive(), 0, "a failed decode holds nothing");
    act(&mut rt, vec![]);
    assert!(!element(&rt, "image-r0"));
}

#[test]
fn an_image_is_decoded_to_the_side_the_host_allows() {
    let (rt, host) = window(1);
    assert_eq!(pump(&rt, &host).len(), 1);
    host.bytes(&id(0), png(4096, 1024));
    wait(&host);
    let AssetState::Ready(pixels) = state(&host, 0) else {
        panic!("decoded: {:?}", state(&host, 0));
    };
    assert_eq!(pixels.size(), (DECODE_SIDE, DECODE_SIDE / 4));
}

#[test]
fn only_a_few_requests_are_out_at_once_and_a_free_place_is_taken_by_the_next_asset() {
    let (rt, host) = window(12);
    let first = pump(&rt, &host);
    assert_eq!(first.len(), MAX_IN_FLIGHT);
    assert!(pump(&rt, &host).is_empty(), "no place is free");
    host.missing(&first[0], "asset_not_found");
    host.failed(&first[1], "unavailable");
    let next = pump(&rt, &host);
    assert_eq!(next.len(), 2);
    assert!(
        next.iter().all(|n| !first.contains(n)),
        "an asset is asked for once"
    );
    // Answering everything, 12 are asked for in all and no more.
    let mut total = first.len() + next.len();
    let mut out: Vec<String> = first[2..].iter().chain(&next).cloned().collect();
    while !out.is_empty() {
        for n in out.drain(..) {
            host.missing(&n, "asset_not_found");
        }
        let more = pump(&rt, &host);
        total += more.len();
        out = more;
    }
    assert_eq!(total, 12);
}

#[test]
fn what_may_stay_decoded_is_bounded_in_images_and_in_pixels() {
    // By count: 1 by 1 images, one more than the host holds.
    let n = MAX_ALIVE + 1;
    let (rt, host) = window(n);
    let mut asked = pump(&rt, &host);
    let mut answered = 0;
    while answered < n {
        for a in asked.drain(..) {
            let i = usize::from_str_radix(&a, 16).expect("an id of this scene");
            host.bytes(&a, png(1, 1));
            answered += 1;
            if i < MAX_ALIVE {
                assert!(!matches!(state(&host, i), AssetState::Failed(_)), "{i}");
            }
        }
        wait(&host);
        asked = pump(&rt, &host);
    }
    assert!(
        matches!(state(&host, MAX_ALIVE), AssetState::Failed(c) if c == TOO_MANY),
        "the one past the limit is refused: {:?}",
        state(&host, MAX_ALIVE)
    );
    assert_eq!(host.alive(), MAX_ALIVE);

    // By pixels: pictures of 2048 by 2048, one file for every asset (the toolkit decodes equal bytes once, and a picture this size is slow
    // to make in a debug build), as many as the limit holds and one more.
    let side = 2048u32;
    let file = png(side, side);
    let fit = (MAX_ALIVE_PIXELS / u64::from(side * side)) as usize;
    let (rt, host) = window(fit + 1);
    let mut asked = pump(&rt, &host);
    let mut done = 0;
    while done < fit + 1 {
        for a in asked.drain(..) {
            host.bytes(&a, file.clone());
            done += 1;
        }
        wait(&host);
        asked = pump(&rt, &host);
    }
    assert!(
        matches!(state(&host, fit), AssetState::Failed(c) if c == TOO_MANY),
        "{:?}",
        state(&host, fit)
    );
    assert_eq!(
        host.alive(),
        fit,
        "the pixels of the images that fit are the limit"
    );
}

#[test]
fn an_image_the_scene_stops_naming_is_let_go_and_asked_for_again_when_named_again() {
    let (mut rt, host) = window(2);
    assert_eq!(pump(&rt, &host).len(), 2);
    host.bytes(&id(0), png(8, 8));
    host.bytes(&id(1), png(8, 8));
    wait(&host);
    assert_eq!(host.alive(), 2);

    // The node that held the first image is deleted: the scene no longer names it.
    rt.update(|s: &mut Mini, _| {
        drop(s.app.dispatch(Action::Delete {
            ids: vec!["r0".into()],
        }))
    });
    rt.frame(0.0);
    assert!(pump(&rt, &host).is_empty());
    assert_eq!(
        host.alive(),
        1,
        "the decoded image of the deleted node went"
    );
    assert!(matches!(state(&host, 1), AssetState::Ready(_)));

    // Undoing brings the node back: the image is asked for again.
    rt.update(|s: &mut Mini, _| drop(s.app.dispatch(Action::Undo {})));
    rt.frame(0.0);
    assert_eq!(pump(&rt, &host), [id(0)]);
}

#[test]
fn a_decoder_that_finishes_wakes_the_window() {
    let woke = Arc::new(AtomicUsize::new(0));
    let host = ImageHost::new();
    {
        let woke = woke.clone();
        host.set_waker(Arc::new(move || {
            woke.fetch_add(1, Ordering::SeqCst);
        }));
    }
    let rt = runtime(mini(&scene(1), host.assets()));
    assert_eq!(host.pump(&rt.state.app).len(), 1);
    host.bytes(&id(0), png(300, 300));
    wait(&host);
    assert!(
        woke.load(Ordering::SeqCst) > 0,
        "the decoder woke the window"
    );
}

use std::sync::Arc;
