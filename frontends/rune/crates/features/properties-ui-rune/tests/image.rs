//! The image picker and the image fill against the real app layer (E8.3.4): what a tile says, the choice, the keyboard of the grid, the
//! failed, loading and empty states with Try again and Load more, the fit, and where the focus goes.

mod common;

use common::*;
use meldframe_app::{Action, AssetPage, FillKind};
use meldframe_ui_rune::bound::{Colour, Theme, colour, size};
use rune::Key;
use serde_json::json;

fn tiles(rt: &Rt) -> Vec<String> {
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

/// The first page of `count` assets arrives for the picker that is open.
fn load(rt: &mut Rt, count: usize) {
    let request = rt.state.app.state().assets.request;
    act(
        rt,
        Action::AssetsLoaded {
            request,
            after: None,
            page: AssetPage {
                assets: assets(0, count),
                next: None,
            },
        },
    );
}

fn focus_key(rt: &Rt) -> Option<String> {
    focused(rt).and_then(|e| e.key)
}

#[test]
fn the_image_type_opens_the_picker_which_says_it_is_loading_and_then_lists_the_tiles_with_a_name() {
    let mut rt = window(nodes(FILE), &["r1"], Theme::Dark);
    click(&mut rt, "prop-fill-type-image");
    assert_eq!(sent_json(&rt), [json!({"type": "openAssets", "id": "r1"})]);
    assert_eq!(
        must(&rt, "image-picker").label.as_deref(),
        Some("Choose an image")
    );
    assert_eq!(must(&rt, "image-picker-loading").role, "status");
    assert!(tiles(&rt).is_empty());
    let request = rt.state.app.state().assets.request;
    act(
        &mut rt,
        Action::AssetsLoaded {
            request,
            after: None,
            page: AssetPage {
                assets: assets(0, 4),
                next: None,
            },
        },
    );
    assert!(element(&rt, "image-picker-loading").is_none());
    assert_eq!(
        tiles(&rt),
        [
            "Image 00000000, PNG, 500 B",
            "Image 00000001, JPEG, 2 KB",
            "Image 00000002, WebP, 3.0 MB",
            "Image 00000003, PNG, 88 KB",
        ]
    );
}

#[test]
fn a_tile_chooses_the_image_with_no_fit_and_the_app_layer_closes_the_picker_and_the_focus_goes_to_the_type()
 {
    let mut rt = window_images(Theme::Dark, 4, false);
    click(&mut rt, "image-tile-2");
    assert_eq!(
        sent_json(&rt),
        [json!({"type": "setImageFill", "id": "r1", "assetId": asset_id(2), "fit": null})]
    );
    assert!(
        element(&rt, "image-picker").is_none(),
        "the app layer closed it"
    );
    let p = rt.state.app.state().properties.clone().unwrap();
    assert_eq!(
        (p.fill_kind, p.image.unwrap().asset_id),
        (FillKind::Image, asset_id(2))
    );
    assert_eq!(focus_key(&rt).as_deref(), Some("prop-fill-type-image"));
    assert!(checked(&rt, "prop-fill-type-image"));
    assert_eq!(
        must(&rt, "prop-fill-image").label.as_deref(),
        Some("Image 00000002")
    );
}

#[test]
fn change_image_opens_the_picker_again_and_marks_the_tile_of_the_image_the_node_has() {
    let mut rt = window_images(Theme::Dark, 4, false);
    click(&mut rt, "image-tile-1");
    click(&mut rt, "prop-fill-image-change");
    assert_eq!(
        sent_json(&rt).last().unwrap(),
        &json!({"type": "openAssets", "id": "r1"})
    );
    let request = rt.state.app.state().assets.request;
    act(
        &mut rt,
        Action::AssetsLoaded {
            request,
            after: None,
            page: AssetPage {
                assets: assets(0, 4),
                next: None,
            },
        },
    );
    let chip = colour(Theme::Dark, Colour::ChipBg).hex();
    let fills: Vec<_> = (0..4)
        .map(|i| must(&rt, &format!("image-tile-{i}")).fill.hex() == chip)
        .collect();
    assert_eq!(
        fills,
        [false, true, false, false],
        "only the current image is marked"
    );
}

#[test]
fn the_fit_is_a_choice_that_keeps_the_image_and_sends_nothing_for_the_fit_it_has() {
    let mut rt = window_images(Theme::Dark, 3, false);
    click(&mut rt, "image-tile-0");
    rt.state.sent.clear();
    assert!(checked(&rt, "prop-fill-image-fit-cover"));
    click(&mut rt, "prop-fill-image-fit-cover");
    assert!(rt.state.sent.is_empty());
    click(&mut rt, "prop-fill-image-fit-contain");
    assert_eq!(
        sent_json(&rt),
        [json!({"type": "setImageFill", "id": "r1", "assetId": asset_id(0), "fit": "contain"})]
    );
    assert!(checked(&rt, "prop-fill-image-fit-contain"));
}

#[test]
fn the_grid_is_one_tab_stop_and_the_arrows_home_end_and_a_row_move_the_cursor() {
    let mut rt = window_images(Theme::Dark, 7, false);
    // Opened with the keyboard the focus goes to the first tile once there is one.
    act(&mut rt, Action::CloseAssets {});
    click(&mut rt, "prop-fill-type-linear");
    click(&mut rt, "prop-fill-type-solid");
    click(&mut rt, "prop-fill-type-image");
    let request = rt.state.app.state().assets.request;
    act(
        &mut rt,
        Action::AssetsLoaded {
            request,
            after: None,
            page: AssetPage {
                assets: assets(0, 7),
                next: None,
            },
        },
    );
    assert_eq!(focus_key(&rt).as_deref(), Some("image-tile-0"));
    press_key(&mut rt, Key::Right);
    assert_eq!(focus_key(&rt).as_deref(), Some("image-tile-1"));
    press_key(&mut rt, Key::Down);
    assert_eq!(
        focus_key(&rt).as_deref(),
        Some("image-tile-4"),
        "a row down"
    );
    press_key(&mut rt, Key::Down);
    assert_eq!(
        focus_key(&rt).as_deref(),
        Some("image-tile-6"),
        "the last tile is the end of the list"
    );
    press_key(&mut rt, Key::Up);
    assert_eq!(focus_key(&rt).as_deref(), Some("image-tile-3"));
    press_key(&mut rt, Key::Home);
    assert_eq!(focus_key(&rt).as_deref(), Some("image-tile-0"));
    press_key(&mut rt, Key::End);
    assert_eq!(focus_key(&rt).as_deref(), Some("image-tile-6"));
    // One Tab stop: Tab leaves the grid, and Shift+Tab comes back to the tile the cursor was on.
    press_key(&mut rt, Key::Tab);
    assert!(
        !focus_key(&rt)
            .unwrap_or_default()
            .starts_with("image-tile-")
    );
    rt.key(rune::KeyEvent {
        key: Key::Tab,
        mods: rune::Mods {
            shift: true,
            ..rune::Mods::default()
        },
    });
    settle(&mut rt);
    assert_eq!(focus_key(&rt).as_deref(), Some("image-tile-6"));
}

#[test]
fn return_on_a_tile_chooses_it_and_escape_and_the_close_button_close_the_picker_and_return_the_focus()
 {
    let mut rt = window_images(Theme::Dark, 3, false);
    click(&mut rt, "image-tile-0");
    click(&mut rt, "prop-fill-image-change");
    load(&mut rt, 3);
    press_key(&mut rt, Key::Escape);
    assert_eq!(
        sent_json(&rt).last().unwrap(),
        &json!({"type": "closeAssets"})
    );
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
}

#[test]
fn a_failed_list_says_why_and_try_again_asks_again_and_an_empty_workspace_says_so() {
    let mut rt = window(nodes(FILE), &["r1"], Theme::Dark);
    click(&mut rt, "prop-fill-type-image");
    let request = rt.state.app.state().assets.request;
    act(
        &mut rt,
        Action::AssetsRequestFailed {
            request,
            code: "unavailable".into(),
        },
    );
    let alert = must(&rt, "image-picker-error");
    assert_eq!(alert.role, "alert");
    assert_eq!(
        alert.label.as_deref(),
        Some("Images could not be loaded (unavailable).")
    );
    assert!(element(&rt, "image-picker-loading").is_none());
    rt.state.sent.clear();
    click(&mut rt, "image-picker-retry");
    assert_eq!(sent_json(&rt), [json!({"type": "retryAssets"})]);
    let request = rt.state.app.state().assets.request;
    act(
        &mut rt,
        Action::AssetsLoaded {
            request,
            after: None,
            page: AssetPage {
                assets: vec![],
                next: None,
            },
        },
    );
    assert!(element(&rt, "image-picker-error").is_none());
    assert_eq!(
        must(&rt, "image-picker-empty").text.as_deref(),
        Some("No images in this workspace yet. An agent can upload one.")
    );
}

#[test]
fn a_page_that_is_not_what_the_server_could_send_fails_the_request_and_never_reaches_a_tile() {
    let mut rt = window(nodes(FILE), &["r1"], Theme::Dark);
    click(&mut rt, "prop-fill-type-image");
    let request = rt.state.app.state().assets.request;
    let mut bad = assets(0, 2);
    bad[1].mime = format!("image/png{}", '\u{202e}');
    act(
        &mut rt,
        Action::AssetsLoaded {
            request,
            after: None,
            page: AssetPage {
                assets: bad,
                next: None,
            },
        },
    );
    assert!(tiles(&rt).is_empty());
    assert_eq!(
        must(&rt, "image-picker-error").label.as_deref(),
        Some("Images could not be loaded (invalid).")
    );
}

#[test]
fn load_more_asks_for_the_next_page_says_it_is_loading_and_the_cap_is_noted() {
    let mut rt = window_images(Theme::Dark, 3, true);
    let more = must(&rt, "image-picker-more");
    assert_eq!(more.label.as_deref(), Some("Load more"));
    click(&mut rt, "image-picker-more");
    assert_eq!(sent_json(&rt), [json!({"type": "loadMoreAssets"})]);
    assert_eq!(
        must(&rt, "image-picker-more").label.as_deref(),
        Some("Loading\u{2026}")
    );
    let s = rt.state.app.state().assets.clone();
    act(
        &mut rt,
        Action::AssetsLoaded {
            request: s.request,
            after: s.next,
            page: AssetPage {
                assets: assets(3, 2),
                next: None,
            },
        },
    );
    assert_eq!(tiles(&rt).len(), 5);
    assert!(
        element(&rt, "image-picker-more").is_none(),
        "the last page has no button"
    );
}

#[test]
fn every_control_of_the_picker_and_of_the_image_row_has_a_name_a_role_and_a_hit_area_of_24_or_more()
{
    for theme in Theme::ALL {
        let mut rt = window_images(theme, 7, true);
        let open: Vec<_> = rt.elements().into_iter().filter(|e| e.focusable).collect();
        for e in open.iter().filter(|e| e.path.contains("/image-picker/")) {
            let what = format!("{} {:?}", theme.name(), e.key);
            assert!(
                e.label.as_deref().is_some_and(|l| !l.trim().is_empty()),
                "{what}: a name"
            );
            assert!(!e.role.is_empty() && e.role != "group", "{what}: a role");
            assert!(
                e.rect[2] >= 24.0 && e.rect[3] >= 24.0,
                "{what}: {:?}",
                e.rect
            );
        }
        assert!(
            open.iter()
                .filter(|e| e.role == "button" && e.path.contains("image-tile-"))
                .count()
                >= 7
        );
        click(&mut rt, "image-tile-0");
        for key in ["prop-fill-image-change", "prop-fill-image-fit-cover"] {
            let e = must(&rt, key);
            assert!(e.focusable && e.rect[3] >= 24.0, "{key}");
            assert!(e.label.is_some(), "{key}");
        }
    }
}

/// The height of the whole panel.
fn panel_height(rt: &Rt) -> f32 {
    must(rt, "properties").rect[3]
}

/// Whether the element is drawn whole inside every clip of its ancestors.
fn whole_in_view(e: &rune::ElementInfo) -> bool {
    e.visible[3] >= e.rect[3] - 0.5 && e.visible[2] >= e.rect[2] - 0.5
}

#[test]
fn a_page_of_200_tiles_scrolls_inside_a_grid_of_a_fixed_height_and_the_panel_stays_short() {
    let few = panel_height(&window_images(Theme::Dark, 3, false));
    let rt = window_images(Theme::Dark, 200, false);
    let grid = must(&rt, "image-tiles");
    let cap = size::CONTROL_LG * 8.0;
    assert!(
        grid.scroll_axes[1],
        "the grid scrolls along the vertical axis"
    );
    assert!(
        (grid.rect[3] - cap).abs() < 0.5,
        "a full grid is {cap} points tall, not {}",
        grid.rect[3]
    );
    // 3 tiles are one row; 200 may add at most the cap to that.
    assert!(
        panel_height(&rt) <= few + cap,
        "200 tiles: {}, 3 tiles: {few}, cap {cap}",
        panel_height(&rt)
    );
    assert!(
        panel_height(&rt) < 2600.0,
        "unscrolled, 67 rows would be over 5,000 points"
    );
}

#[test]
fn the_keys_of_the_grid_scroll_the_tile_they_focus_into_view() {
    let mut rt = window(nodes(FILE), &["r1"], Theme::Dark);
    click(&mut rt, "prop-fill-type-image");
    load(&mut rt, 200);
    assert_eq!(focus_key(&rt).as_deref(), Some("image-tile-0"));
    assert!(whole_in_view(&must(&rt, "image-tile-0")));
    assert!(
        !whole_in_view(&must(&rt, "image-tile-199")),
        "the last tile starts out of the window of the grid"
    );
    for _ in 0..20 {
        press_key(&mut rt, Key::Down);
    }
    assert_eq!(focus_key(&rt).as_deref(), Some("image-tile-60"));
    assert!(
        whole_in_view(&must(&rt, "image-tile-60")),
        "twenty rows down is still in the window"
    );
    assert!(
        !whole_in_view(&must(&rt, "image-tile-0")),
        "and the first row has scrolled away"
    );
    press_key(&mut rt, Key::End);
    assert_eq!(focus_key(&rt).as_deref(), Some("image-tile-199"));
    assert!(whole_in_view(&must(&rt, "image-tile-199")));
    for _ in 0..70 {
        press_key(&mut rt, Key::Up);
    }
    assert_eq!(focus_key(&rt).as_deref(), Some("image-tile-0"));
    assert!(whole_in_view(&must(&rt, "image-tile-0")));
}

#[test]
fn a_size_that_rounds_to_1024_kb_is_1_mb_and_the_steps_around_it_are_where_they_were() {
    let mut rt = window(nodes(FILE), &["r1"], Theme::Dark);
    click(&mut rt, "prop-fill-type-image");
    let request = rt.state.app.state().assets.request;
    let sizes = [1023, 1024, 1_048_063, 1_048_064, 1_048_575, 1_048_576];
    let mut page = assets(0, sizes.len());
    for (a, bytes) in page.iter_mut().zip(sizes) {
        a.bytes = bytes;
        a.mime = "image/png".into();
    }
    act(
        &mut rt,
        Action::AssetsLoaded {
            request,
            after: None,
            page: AssetPage {
                assets: page,
                next: None,
            },
        },
    );
    let said: Vec<_> = tiles(&rt)
        .iter()
        .map(|l| l.rsplit(", ").next().unwrap().to_owned())
        .collect();
    assert_eq!(
        said,
        ["1023 B", "1 KB", "1023 KB", "1.0 MB", "1.0 MB", "1.0 MB"]
    );
}
