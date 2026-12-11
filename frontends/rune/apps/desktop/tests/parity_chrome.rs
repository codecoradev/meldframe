//! The chrome the web layout has that the editor root lacked (E8.3.12, the Rune counterpart of the parts of
//! `packages/web-shell/scripts/layout-e2e.mjs`, `palette-e2e.mjs` and `packages/web-chrome/scripts/overlays-e2e.mjs` that draw the shell's
//! own controls): the File menu of the Layers header, the New frame menu of the tool bar, the zoom menu of the status strip, the
//! Shortcuts button, the light theme and the "Auto layout on canvas" switch that starts on. Every press is an `Action` the app layer
//! already has or an entry of its catalogue (`App::palette`), so these tests also ask that a row does what the same entry does.
//! Headless on Linux with the real app layer: no macOS window, no GPU, no screen reader, and the app layer's stub text measurer.

use meldframe_app::{Action, Overlay, ZoomCommand};
use meldframe_desktop::State;
use meldframe_desktop::editor::Root;
use meldframe_desktop::headless;
use meldframe_ui_rune::bound::{Colour, Theme, colour};
use rune::Key;

#[allow(dead_code)]
mod common;
use common::design::*;
use common::parity::*;

const SIZES: [(f32, f32); 2] = [(1440.0, 900.0), (1280.0, 800.0)];

fn open(size: (f32, f32), select: &'static [&'static str]) -> Rt {
    let mut rt = headless::runtime_of(Root::Editor, size, move || {
        state(select.iter().map(|s| (*s).to_owned()).collect())
    });
    settle(&mut rt);
    rt
}

fn ids(rt: &Rt) -> Vec<String> {
    rt.state
        .app()
        .nodes()
        .iter()
        .map(|n| n.id.clone())
        .collect()
}

fn overlay(rt: &Rt) -> Option<Overlay> {
    rt.state.app().state().overlay
}

/// Whether the accessibility node keyed `key` says it is disabled.
fn disabled(rt: &Rt, key: &str) -> bool {
    fn find(n: &serde_json::Value, key: &str) -> Option<serde_json::Value> {
        if n["key"] == key {
            return Some(n.clone());
        }
        n["children"].as_array()?.iter().find_map(|c| find(c, key))
    }
    find(&rt.accessibility_json(), key)
        .unwrap_or_else(|| panic!("no accessibility node keyed {key}"))["states"]
        .as_array()
        .is_some_and(|s| s.iter().any(|v| v == "disabled"))
}

/// The keys of the rows a menu shows, in order.
fn rows(rt: &Rt) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter(|e| e.role == "menuitem" && !e.exiting)
        .filter_map(|e| e.key)
        .collect()
}

fn has_text(rt: &Rt, word: &str) -> bool {
    rt.elements().iter().any(|e| {
        !e.exiting && (e.text.as_deref() == Some(word) || e.label.as_deref() == Some(word))
    })
}

fn hex(c: rune::Color) -> String {
    c.hex()
}

#[test]
fn the_zoom_readout_is_a_menu_button_whose_rows_are_the_zoom_commands_and_the_camera_follows() {
    for size in SIZES {
        let mut rt = open(size, &[]);
        let zoom = must(&rt, "zoom");
        assert_eq!(zoom.role, "button", "the readout is a button now");
        assert_eq!(zoom.label.as_deref(), Some("Zoom 100%"));
        assert!(
            has_text(&rt, "100%"),
            "it shows the zoom as a whole percent"
        );
        assert!(
            zoom.rect[2] >= 24.0 && zoom.rect[3] >= 24.0,
            "a hit area of 24 points or more"
        );
        assert!(rows(&rt).is_empty(), "closed: no rows");
        click(&mut rt, "zoom");
        assert_eq!(
            rows(&rt),
            [
                "zoom-in",
                "zoom-out",
                "zoom-reset",
                "zoom-fit",
                "zoom-fit-selection"
            ],
            "{size:?}: the five commands of the web menu, in its order"
        );
        let labels: Vec<String> = [
            "zoom-in",
            "zoom-out",
            "zoom-reset",
            "zoom-fit",
            "zoom-fit-selection",
        ]
        .iter()
        .map(|k| must(&rt, k).label.unwrap_or_default())
        .collect();
        assert_eq!(
            labels,
            [
                "Zoom in",
                "Zoom out",
                "Zoom to 100%",
                "Fit all",
                "Zoom to selection"
            ]
        );
        // A row is what the same command makes of the camera in the app layer.
        let mut by_action = open(size, &[]);
        act(&mut by_action, vec![Action::zoom(ZoomCommand::In)]);
        click(&mut rt, "zoom-in");
        assert_eq!(
            rt.state.app().state().camera,
            by_action.state.app().state().camera,
            "{size:?}: Zoom in is the app layer's own command"
        );
        assert!(rows(&rt).is_empty(), "the menu closed on the pick");
        assert!(
            rt.state.app().state().camera.zoom > 1.0 && !has_text(&rt, "100%"),
            "the readout follows the camera"
        );
        // Zoom to 100% from the menu puts it back.
        click(&mut rt, "zoom");
        click(&mut rt, "zoom-reset");
        assert!(has_text(&rt, "100%"));
    }
}

#[test]
fn escape_closes_the_zoom_menu_and_gives_the_focus_back_to_the_readout() {
    let mut rt = open(SIZES[0], &[]);
    tab_to(&mut rt, "zoom");
    press(&mut rt, Key::Enter);
    assert!(!rows(&rt).is_empty(), "Return opened it from the keyboard");
    assert_eq!(
        focused(&rt).as_deref(),
        Some("zoom-in"),
        "the first row has the focus"
    );
    press(&mut rt, Key::Down);
    press(&mut rt, Key::Escape);
    assert!(rows(&rt).is_empty(), "Escape closed it");
    assert_eq!(
        focused(&rt).as_deref(),
        Some("zoom"),
        "the focus went back to the readout"
    );
}

#[test]
fn the_new_frame_menu_lists_each_preset_with_its_size_and_a_row_makes_that_frame() {
    let presets = [
        ("preset-desktop", "Desktop", "1440 \u{d7} 900"),
        ("preset-desktopHd", "Desktop HD", "1920 \u{d7} 1080"),
        ("preset-tablet", "Tablet", "768 \u{d7} 1024"),
        ("preset-mobile", "Mobile", "390 \u{d7} 844"),
        ("preset-phoneSmall", "Phone small", "375 \u{d7} 667"),
        ("preset-a4", "A4", "595 \u{d7} 842"),
        ("preset-letter", "Letter", "612 \u{d7} 792"),
    ];
    let mut rt = open((1440.0, 1400.0), &[]);
    assert_eq!(
        must(&rt, "frame-presets").label.as_deref(),
        Some("New frame")
    );
    click(&mut rt, "frame-presets");
    assert_eq!(
        rows(&rt),
        presets.iter().map(|p| p.0.to_owned()).collect::<Vec<_>>(),
        "a row for each preset, in the web menu's order"
    );
    for (key, name, size) in presets {
        let row = must(&rt, key);
        assert!(
            row.label.as_deref().is_some_and(|l| l.starts_with(name)),
            "{key}: named {name}: {:?}",
            row.label
        );
        assert!(has_text(&rt, size), "{key}: shows {size}");
    }
    let before = ids(&rt);
    click(&mut rt, "preset-a4");
    let made: Vec<_> = rt
        .state
        .app()
        .nodes()
        .iter()
        .filter(|n| !before.contains(&n.id))
        .cloned()
        .collect();
    assert_eq!(made.len(), 1, "one frame");
    assert_eq!((made[0].w, made[0].h), (595.0, 842.0), "the A4 size");
    assert_eq!(made[0].parent_id, None, "a top-level frame");
    assert!(rows(&rt).is_empty(), "the menu closed");
    // The same entry of the app layer's catalogue makes the same frame.
    let mut other = open((1440.0, 1400.0), &[]);
    let known = ids(&other);
    other.update(|s, _| s.run_palette("preset-a4"));
    settle(&mut other);
    let twin: Vec<_> = other
        .state
        .app()
        .nodes()
        .iter()
        .filter(|n| !known.contains(&n.id))
        .cloned()
        .collect();
    assert_eq!(
        (twin[0].x, twin[0].y, twin[0].w, twin[0].h),
        (made[0].x, made[0].y, made[0].w, made[0].h),
        "the row is the palette entry: the same place and size"
    );
}

#[test]
fn the_file_menu_has_files_and_export_and_make_a_variant_off_until_a_frame_is_selected() {
    let mut rt = open(SIZES[0], &[]);
    assert_eq!(must(&rt, "file-menu").label.as_deref(), Some("File menu"));
    click(&mut rt, "file-menu");
    assert_eq!(rows(&rt), ["files", "export", "variant"]);
    assert_eq!(must(&rt, "export").label.as_deref(), Some("Export\u{2026}"));
    assert_eq!(
        must(&rt, "variant").label.as_deref(),
        Some("Make a variant")
    );
    assert!(
        disabled(&rt, "export") && disabled(&rt, "variant"),
        "nothing is selected"
    );
    press(&mut rt, Key::Escape);
    assert!(rows(&rt).is_empty());
    assert_eq!(
        focused(&rt).as_deref(),
        Some("file-menu"),
        "the focus is back on the trigger"
    );
}

#[test]
fn export_opens_the_export_dialog_for_the_selected_frame_and_the_focus_returns_to_the_menu_button()
{
    let mut rt = open((1440.0, 2600.0), &["root"]);
    click(&mut rt, "file-menu");
    assert!(!disabled(&rt, "export"), "a frame is selected");
    click(&mut rt, "export");
    assert!(rows(&rt).is_empty(), "the menu closed");
    assert!(
        rt.state.app().state().export.dialog.is_some(),
        "the Export dialog is open"
    );
    assert!(
        element(&rt, "export-dialog").is_some() || has_text(&rt, "Export"),
        "and drawn"
    );
    press(&mut rt, Key::Escape);
    assert!(
        rt.state.app().state().export.dialog.is_none(),
        "Escape closed it"
    );
    assert_eq!(
        focused(&rt).as_deref(),
        Some("file-menu"),
        "the focus went back to the button that opened the menu"
    );
}

#[test]
fn make_a_variant_copies_the_selected_frame_as_the_palette_entry_does() {
    let mut rt = open(SIZES[0], &["root"]);
    let known = ids(&rt);
    click(&mut rt, "file-menu");
    click(&mut rt, "variant");
    let made = |rt: &Rt| -> Vec<(String, String, bool)> {
        rt.state
            .app()
            .nodes()
            .iter()
            .filter(|n| !known.contains(&n.id))
            .map(|n| {
                let selected = rt.state.app().state().selection.contains(&n.id);
                (n.name.clone(), format!("{:?}", n.kind), selected)
            })
            .collect()
    };
    let new = made(&rt);
    assert!(
        new.iter()
            .any(|(name, _, selected)| name == "Page variant" && *selected),
        "the copy is named after the frame and selected: {new:?}"
    );
    assert!(new.len() > 1, "the frame and what it holds: {new:?}");
    // The same entry of the app layer's catalogue makes the same copy.
    let mut twin = open(SIZES[0], &["root"]);
    twin.update(|s, _| s.run_palette("variant"));
    settle(&mut twin);
    assert_eq!(made(&twin), new, "the row is the palette entry");
}

#[test]
fn the_folded_left_card_carries_the_file_menu_too() {
    let mut rt = open(SIZES[0], &["root"]);
    click(&mut rt, "layers-toggle");
    assert!(element(&rt, "top-left-card").is_some());
    click(&mut rt, "file-menu");
    assert_eq!(rows(&rt), ["files", "export", "variant"]);
    click(&mut rt, "export");
    assert!(rt.state.app().state().export.dialog.is_some());
}

#[test]
fn the_shortcuts_button_opens_the_sheet_says_so_and_the_focus_goes_back_on_escape() {
    for size in SIZES {
        let mut rt = open(size, &[]);
        let button = must(&rt, "shortcuts");
        assert_eq!(button.label.as_deref(), Some("Shortcuts"));
        assert_eq!(
            (button.rect[2], button.rect[3]),
            (32.0, 32.0),
            "{size:?}: the web's 32 point button"
        );
        assert_eq!(pressed(&rt, "shortcuts"), Some(false));
        let rest_fill = button.fill;
        // 20 from the bottom, 16 right of the Layers card (its inset and width and the space token).
        assert_eq!(size.1 - (button.rect[1] + button.rect[3]), 20.0);
        assert_eq!(button.rect[0], 12.0 + 260.0 + 16.0);
        for other in ["toolbar", "status-strip", "layers-card", "right-card"] {
            let o = must(&rt, other).rect;
            let b = button.rect;
            assert!(
                !(b[0] < o[0] + o[2]
                    && o[0] < b[0] + b[2]
                    && b[1] < o[1] + o[3]
                    && o[1] < b[1] + b[3]),
                "{size:?}: the button overlaps {other}"
            );
        }
        click(&mut rt, "shortcuts");
        assert_eq!(overlay(&rt), Some(Overlay::Help), "the sheet is open");
        assert!(element(&rt, "sheet").is_some());
        // The page under the sheet is inert and leaves the accessibility tree, so the pressed state is read from how the button is
        // drawn: the selected look, the fill a pressed icon button has and a resting one does not.
        assert_ne!(
            hex(must(&rt, "shortcuts").fill),
            hex(rest_fill),
            "{size:?}: the button is drawn pressed while the sheet is open"
        );
        press(&mut rt, Key::Escape);
        assert_eq!(overlay(&rt), None);
        assert_eq!(
            focused(&rt).as_deref(),
            Some("shortcuts"),
            "the focus went back to the button"
        );
        assert_eq!(
            pressed(&rt, "shortcuts"),
            Some(false),
            "and it is drawn at rest again"
        );
    }
}

#[test]
fn the_shortcuts_button_follows_the_layers_card_when_it_folds() {
    let mut rt = open(SIZES[0], &[]);
    click(&mut rt, "layers-toggle");
    let b = must(&rt, "shortcuts").rect;
    assert_eq!(b[0], 16.0, "16 from the edge with no card");
}

/// Every colour of the theme's surfaces: the canvas, a card and the raised surface of a menu.
fn surfaces(theme: Theme) -> [String; 3] {
    [
        hex(colour(theme, Colour::Canvas)),
        hex(colour(theme, Colour::Surface)),
        hex(colour(theme, Colour::SurfaceRaised)),
    ]
}

#[test]
fn the_theme_switch_draws_the_whole_window_in_the_light_tokens_and_back() {
    let mut rt = open(SIZES[0], &["r1"]);
    assert_eq!(rt.state.theme(), Theme::Dark, "dark is the default");
    let switch = must(&rt, "theme");
    assert_eq!(switch.label.as_deref(), Some("Light theme"));
    assert_eq!(pressed(&rt, "theme"), Some(false));
    assert!(switch.rect[2] >= 24.0 && switch.rect[3] >= 24.0);
    assert_eq!(
        hex(must(&rt, "layers-card").fill),
        hex(colour(Theme::Dark, Colour::Surface))
    );
    click(&mut rt, "theme");
    assert_eq!(rt.state.theme(), Theme::Light);
    assert_eq!(pressed(&rt, "theme"), Some(true));
    for (key, role) in [
        ("layers-card", Colour::Surface),
        ("right-card", Colour::Surface),
        ("toolbar", Colour::Surface),
        ("editor", Colour::Canvas),
        ("canvas-host", Colour::Canvas),
    ] {
        assert_eq!(
            hex(must(&rt, key).fill),
            hex(colour(Theme::Light, role)),
            "{key} is drawn in the light table"
        );
    }
    // Nothing of the window is still the dark surface: the panels, the bar and the canvas read the same theme.
    let dark = surfaces(Theme::Dark);
    let light = surfaces(Theme::Light);
    let stale: Vec<String> = rt
        .elements()
        .into_iter()
        .filter(|e| !e.exiting && e.opacity > 0.0)
        .filter(|e| {
            let f = hex(e.fill);
            dark.contains(&f) && !light.contains(&f)
        })
        .map(|e| format!("{:?} {}", e.key, hex(e.fill)))
        .collect();
    assert!(
        stale.is_empty(),
        "elements still in a dark surface: {stale:?}"
    );
    // The overlays and the menus take it as well.
    click(&mut rt, "zoom");
    assert_eq!(
        hex(must(&rt, "zoom-rows-menu").fill),
        hex(colour(Theme::Light, Colour::SurfaceRaised)),
        "the menu is the light raised surface"
    );
    press(&mut rt, Key::Escape);
    click(&mut rt, "shortcuts");
    let sheet = must(&rt, "sheet");
    assert!(
        light.contains(&hex(sheet.fill)),
        "the sheet is a light card: {}",
        hex(sheet.fill)
    );
    press(&mut rt, Key::Escape);
    click(&mut rt, "theme");
    assert_eq!(rt.state.theme(), Theme::Dark);
    assert_eq!(
        hex(must(&rt, "layers-card").fill),
        hex(colour(Theme::Dark, Colour::Surface))
    );
}

#[test]
fn the_choice_of_theme_is_not_kept_by_a_window_made_again() {
    let mut first = open(SIZES[0], &[]);
    click(&mut first, "theme");
    assert_eq!(first.state.theme(), Theme::Light);
    // No platform adapter stores it, so a window made again is dark: the report says so and no test pretends otherwise.
    let second = open(SIZES[0], &[]);
    assert_eq!(second.state.theme(), Theme::Dark);
}

#[test]
fn the_shell_starts_with_auto_layout_on_canvas_on_and_the_palette_says_so() {
    let mut rt = open(SIZES[0], &[]);
    assert!(
        rt.state.app().layout_on_canvas(),
        "the web page's default is on, and so is the shell's"
    );
    let detail = |rt: &Rt| {
        rt.state
            .app()
            .palette("auto layout", false)
            .into_iter()
            .find(|e| e.id == "auto-layout")
            .and_then(|e| e.detail)
    };
    assert_eq!(detail(&rt).as_deref(), Some("On: choose to turn off"));
    rt.update(|s: &mut State, _| s.run_palette("auto-layout"));
    settle(&mut rt);
    assert!(
        !rt.state.app().layout_on_canvas(),
        "the entry turned it off"
    );
    assert_eq!(detail(&rt).as_deref(), Some("Off: choose to turn on"));
    // Nothing stores the choice: a window made again starts on, as a reload of the page would without storage.
    let again = open(SIZES[0], &[]);
    assert!(again.state.app().layout_on_canvas());
}
