//! Image fill picking through the editor root's window (E8.3.12, the Rune counterpart of
//! `packages/web-panels/scripts/image-fill-e2e.mjs`): the Image type of the Fill section opens the picker in the right card, the
//! tiles name the images the Workspace holds, a tile or the keyboard chooses one as one op, the fit is a choice, Change image opens the
//! picker again, one undo takes back each choice, and another actor's fill shows in the panel. The picker's own states (failed list,
//! empty, Load more, a page that is not what the server could send, 200 tiles) are `properties-ui-rune/tests/image.rs`.
//!
//! The image on the canvas: the shell asks for the asset a tile chose, the host decodes the bytes and the canvas draws it (a plain
//! assertion since the host half of the images; the refusals are `images.rs`).
//!
//! Not asked, and why: the thumbnails of the tiles (a tile draws a block that names the type, the images are
//! not fetched), the route of the list and of an asset (`GET /v1/assets` is the server's and the net crate's), a second Workspace
//! that must see none of the images (the server's), and a failed thumbnail with Retry previews (there is no thumbnail). Headless on
//! Linux, the real app layer; no macOS window and no screen reader.

use meldframe_app::{Action, AssetInfo, AssetPage, Effect};
use meldframe_protocol::Node;
use rune::Key;
use serde_json::{Value, json};

#[allow(dead_code)]
mod common;
use common::design::*;
use common::parity::*;

fn file() -> Vec<Node> {
    serde_json::from_value(json!([
        {"id": "root", "type": "frame", "name": "Page", "x": 0, "y": 0, "w": 800, "h": 560},
        {"id": "r1", "type": "rect", "name": "Box", "parentId": "root", "x": 10, "y": 20, "w": 100, "h": 50, "fill": "#cc3333"},
        {"id": "r2", "type": "rect", "name": "Twin", "parentId": "root", "x": 200, "y": 20, "w": 100, "h": 50, "fill": "#33cc33"}
    ]))
    .expect("the nodes parse")
}

fn asset_id(i: usize) -> String {
    format!("{i:08x}{}", "ab".repeat(28))
}

fn assets(count: usize) -> Vec<AssetInfo> {
    const MIMES: [&str; 3] = ["image/png", "image/jpeg", "image/webp"];
    (0..count)
        .map(|i| AssetInfo {
            id: asset_id(i),
            bytes: 500 + 1000 * i as u64,
            mime: MIMES[i % MIMES.len()].into(),
        })
        .collect()
}

/// The first page of `count` assets arrives for the picker that is open.
fn load(rt: &mut Rt, count: usize) {
    let request = rt.state.app().state().assets.request;
    act(
        rt,
        vec![Action::AssetsLoaded {
            request,
            after: None,
            page: AssetPage {
                assets: assets(count),
                next: None,
            },
        }],
    );
}

/// The picker of `r1` opened with the pointer and its page read.
fn open_picker(count: usize) -> Rt {
    let mut rt = window_with(file(), &["r1"]);
    click(&mut rt, "prop-fill-type-image");
    load(&mut rt, count);
    rt
}

fn tile_labels(rt: &Rt) -> Vec<String> {
    let mut t: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| {
            e.key
                .as_deref()
                .is_some_and(|k| k.starts_with("image-tile-"))
                && e.role == "button"
        })
        .collect();
    t.sort_by(|a, b| {
        (a.rect[1], a.rect[0])
            .partial_cmp(&(b.rect[1], b.rect[0]))
            .unwrap()
    });
    t.into_iter().filter_map(|e| e.label).collect()
}

fn focus_key(rt: &Rt) -> Option<String> {
    focused(rt)
}

/// The image of a node as the file's JSON names it.
fn image(rt: &Rt, id: &str) -> Value {
    serde_json::to_value(node(rt, id).expect("the node")).expect("data")["image"].clone()
}

/// The effects of the outbox that ask for a page of assets.
fn fetches(rt: &Rt) -> usize {
    rt.state
        .outbox()
        .iter()
        .filter(|e| matches!(e, Effect::FetchAssets { .. }))
        .count()
}

/// The ops of the outbox as JSON.
fn sent(rt: &Rt) -> Vec<Value> {
    ops(rt)
        .iter()
        .map(|c| serde_json::to_value(c).expect("data"))
        .collect()
}

#[test]
fn the_image_type_opens_the_picker_in_the_card_asks_for_the_images_and_the_tiles_name_them() {
    let mut rt = window_with(file(), &["r1"]);
    click(&mut rt, "prop-fill-type-image");
    assert_eq!(fetches(&rt), 1, "one request for the first page");
    let picker = must(&rt, "image-picker");
    assert_eq!(picker.label.as_deref(), Some("Choose an image"));
    let card = must(&rt, "right-card");
    assert!(
        picker.rect[0] >= card.rect[0] - 0.5
            && picker.rect[0] + picker.rect[2] <= card.rect[0] + card.rect[2] + 0.5,
        "the picker is inside the right card: {:?} in {:?}",
        picker.rect,
        card.rect
    );
    assert_eq!(must(&rt, "image-picker-loading").role, "status");
    assert!(tile_labels(&rt).is_empty());
    load(&mut rt, 4);
    assert!(element(&rt, "image-picker-loading").is_none());
    assert_eq!(
        tile_labels(&rt),
        [
            "Image 00000000, PNG, 500 B",
            "Image 00000001, JPEG, 1 KB",
            "Image 00000002, WebP, 2 KB",
            "Image 00000003, PNG, 3 KB",
        ]
    );
    for i in 0..4 {
        let t = must(&rt, &format!("image-tile-{i}"));
        assert!(
            t.rect[2] >= 24.0 && t.rect[3] >= 24.0,
            "tile {i}: {:?}",
            t.rect
        );
        assert!(
            t.visible[2] >= t.rect[2] - 0.5 && t.visible[3] >= t.rect[3] - 0.5,
            "tile {i} is whole in the card: {:?} of {:?}",
            t.visible,
            t.rect
        );
    }
}

#[test]
fn a_tile_pressed_with_the_pointer_fills_the_node_with_one_op_closes_the_picker_and_the_focus_goes_to_the_type()
 {
    let mut rt = open_picker(4);
    click(&mut rt, "image-tile-2");
    assert_eq!(sent(&rt).len(), 1, "one op: {:?}", sent(&rt));
    assert_eq!(image(&rt, "r1")["assetId"], asset_id(2).as_str());
    assert_eq!(image(&rt, "r1")["fit"], "cover", "the app layer's own fit");
    assert!(image(&rt, "r2").is_null(), "no other node was touched");
    assert!(
        element(&rt, "image-picker").is_none(),
        "the app layer closed it"
    );
    assert_eq!(focus_key(&rt).as_deref(), Some("prop-fill-type-image"));
    assert_eq!(pressed(&rt, "prop-fill-type-image"), Some(true));
    assert_eq!(
        must(&rt, "prop-fill-image").label.as_deref(),
        Some("Image 00000002")
    );
}

#[test]
fn the_fit_is_a_choice_one_op_for_a_new_fit_and_none_for_the_fit_it_has() {
    let mut rt = open_picker(3);
    click(&mut rt, "image-tile-0");
    let before = sent(&rt).len();
    click(&mut rt, "prop-fill-image-fit-cover");
    assert_eq!(
        sent(&rt).len(),
        before,
        "cover is what it has: nothing is sent"
    );
    click(&mut rt, "prop-fill-image-fit-contain");
    assert_eq!(sent(&rt).len(), before + 1, "one op for contain");
    assert_eq!(image(&rt, "r1")["fit"], "contain");
    assert_eq!(
        image(&rt, "r1")["assetId"],
        asset_id(0).as_str(),
        "the fit keeps the image"
    );
}

#[test]
fn change_image_opens_the_picker_again_and_another_choice_is_one_more_op() {
    let mut rt = open_picker(3);
    click(&mut rt, "image-tile-0");
    click(&mut rt, "prop-fill-image-change");
    assert_eq!(fetches(&rt), 2, "the picker asked for the list again");
    load(&mut rt, 3);
    click(&mut rt, "image-tile-1");
    assert_eq!(image(&rt, "r1")["assetId"], asset_id(1).as_str());
    assert_eq!(sent(&rt).len(), 2, "one op for each choice");
}

#[test]
fn one_undo_takes_back_each_choice_in_turn_and_the_panel_follows() {
    let mut rt = open_picker(3);
    click(&mut rt, "image-tile-0");
    click(&mut rt, "prop-fill-image-change");
    load(&mut rt, 3);
    click(&mut rt, "image-tile-1");
    click(&mut rt, "undo");
    assert_eq!(
        image(&rt, "r1")["assetId"],
        asset_id(0).as_str(),
        "the first undo brings the first image back"
    );
    assert_eq!(
        must(&rt, "prop-fill-image").label.as_deref(),
        Some("Image 00000000")
    );
    click(&mut rt, "undo");
    assert!(
        image(&rt, "r1").is_null(),
        "the second takes the image away"
    );
    assert!(
        element(&rt, "prop-fill-image-change").is_none(),
        "the image row goes with the image"
    );
}

#[test]
fn the_keyboard_opens_the_picker_with_the_focus_on_the_first_tile_walks_the_grid_and_chooses() {
    // The type is a radio group, whose arrows choose a type, so the keyboard way to the picker is Change image of a node that has one.
    let mut rt = window_with(file(), &["r1"]);
    let agent = patch(
        "r1",
        serde_json::from_value(json!({"image": {"assetId": asset_id(5), "fit": "cover"}}))
            .expect("a patch"),
    );
    act(&mut rt, vec![from_another_actor(1, agent)]);
    tab_to(&mut rt, "prop-fill-image-change");
    press(&mut rt, Key::Enter);
    assert!(element(&rt, "image-picker").is_some(), "Enter opens it");
    load(&mut rt, 7);
    assert_eq!(focus_key(&rt).as_deref(), Some("image-tile-0"));
    press(&mut rt, Key::Right);
    assert_eq!(focus_key(&rt).as_deref(), Some("image-tile-1"));
    press(&mut rt, Key::Down);
    assert_eq!(
        focus_key(&rt).as_deref(),
        Some("image-tile-4"),
        "a row down"
    );
    press(&mut rt, Key::Home);
    assert_eq!(focus_key(&rt).as_deref(), Some("image-tile-0"));
    press(&mut rt, Key::End);
    assert_eq!(focus_key(&rt).as_deref(), Some("image-tile-6"));
    press(&mut rt, Key::Enter);
    assert_eq!(image(&rt, "r1")["assetId"], asset_id(6).as_str());
    assert!(element(&rt, "image-picker").is_none());
    assert_eq!(focus_key(&rt).as_deref(), Some("prop-fill-type-image"));
}

#[test]
fn escape_and_the_close_button_close_the_picker_send_nothing_to_the_file_and_return_the_focus() {
    let mut rt = open_picker(3);
    click(&mut rt, "image-tile-0");
    click(&mut rt, "prop-fill-image-change");
    load(&mut rt, 3);
    let ops_before = sent(&rt).len();
    press(&mut rt, Key::Escape);
    assert!(element(&rt, "image-picker").is_none());
    assert_eq!(focus_key(&rt).as_deref(), Some("prop-fill-type-image"));
    click(&mut rt, "prop-fill-image-change");
    assert_eq!(
        must(&rt, "image-picker-close").label.as_deref(),
        Some("Close image picker")
    );
    click(&mut rt, "image-picker-close");
    assert!(element(&rt, "image-picker").is_none());
    assert_eq!(focus_key(&rt).as_deref(), Some("prop-fill-type-image"));
    assert_eq!(sent(&rt).len(), ops_before, "closing is no edit");
    assert_eq!(image(&rt, "r1")["assetId"], asset_id(0).as_str());
}

#[test]
fn an_image_an_agent_set_shows_in_the_image_row_and_opens_no_picker() {
    let mut rt = window_with(file(), &["r1"]);
    let agent = patch(
        "r1",
        serde_json::from_value(json!({
            "image": {"assetId": asset_id(5), "fit": "contain"}
        }))
        .expect("a patch"),
    );
    act(&mut rt, vec![from_another_actor(1, agent)]);
    assert_eq!(
        must(&rt, "prop-fill-image").label.as_deref(),
        Some("Image 00000005")
    );
    assert!(
        element(&rt, "image-picker").is_none(),
        "nothing opened the picker"
    );
}

#[test]
fn the_canvas_draws_the_image_a_tile_chose_once_the_shell_has_its_bytes() {
    // The web canvas draws the image (`image-fill-e2e.mjs` counts its pixels). Here the choice is one op, the shell asks the network half
    // for the asset (the test reads the ask from the host and answers it as the net half does), the host decodes the bytes and the canvas
    // draws the image over the node's fill. `images.rs` has the refusals; `canvas-ui-rune/tests/rich_pixels.rs` the pixels.
    let mut rt = open_picker(2);
    click(&mut rt, "image-tile-0");
    assert_eq!(image(&rt, "r1")["assetId"], asset_id(0).as_str());
    assert!(
        element(&rt, "box-r1").is_none(),
        "until the bytes come the node is its flat fill"
    );
    assert_eq!(rt.state.images().asked(), [asset_id(0)]);
    let id = asset_id(0);
    rt.update(|s, _| {
        s.asset_arrived(&id, meldframe_net_core::Fetched::Bytes(png_bytes(8, 4)));
    });
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while element(&rt, "image-r1").is_none() {
        assert!(std::time::Instant::now() < until, "the image was not drawn");
        std::thread::sleep(std::time::Duration::from_millis(5));
        rt.frame(0.0);
    }
    assert!(
        element(&rt, "box-r1").is_some(),
        "the image sits in the body of the node"
    );
}
