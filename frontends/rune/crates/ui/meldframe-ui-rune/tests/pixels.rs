//! What a golden of the element tree cannot say, read in the pixels of Rune's headless render (E8.3.1). The goldens do not prove
//! how a forced focus or a disabled control looks: the ring is an outline and the dimming a layer opacity, and neither is in the
//! tree dump (the `focus` golden equals `default`, and `disabled` differs by `focusable` and the accessibility state only). This
//! test reads them in the pixels, in both themes, for the focus ring of the button variants, the icon button, the switch and the
//! field, and for the dimming of a disabled button and switch.
//!
//! Rune's kit draws the ring (2 points out, 2 wide) and the dimming (half) from numbers written in its own source, not from the
//! kit it is given, so this is also the test that fails when a bump of Rune changes either (the decision-46 checklist runs it).
//!
//! The render needs a Vulkan adapter: on Linux with no GPU, SwiftShader's (`VK_ICD_FILENAMES=<path>/vk_swiftshader_icd.json`, the
//! one in a Playwright Chromium install; another build was rejected by wgpu with a readback validation error). Without one the
//! test prints SKIPPED, as the render test of the desktop shell does, and `MELDFRAME_REQUIRE_GPU` makes that a failure: pull
//! request CI sets neither, so there it is skipped. The pixels are that adapter's, so the test reads a few of them with a
//! tolerance and keeps no PNG.

use meldframe_ui_rune::bound::{self, Colour, Theme, opacity, stroke};
use meldframe_ui_rune::gallery::{self, Gallery, Kind, Six};

/// The RGB of the pixels of the render of a scene.
struct Shot {
    width: usize,
    rgba: Vec<u8>,
}

impl Shot {
    fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let i = (y as usize * self.width + x as usize) * 4;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]].map(f32::from)
    }
}

fn shot(kind: Kind, six: Six, theme: Theme) -> Shot {
    let path = std::env::temp_dir().join(format!(
        "meldframe-kit-{}-{}-{six:?}-{}.png",
        std::process::id(),
        kind.name(),
        theme.name()
    ));
    gallery::snap(&Gallery::new(kind, six, theme), &path).expect("the headless render runs");
    let decoder = png::Decoder::new(std::fs::File::open(&path).expect("the png"));
    let mut reader = decoder.read_info().expect("a png");
    let mut rgba = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut rgba).expect("a frame");
    std::fs::remove_file(&path).ok();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    Shot {
        width: info.width as usize,
        rgba,
    }
}

/// The box `[x, y, w, h]` of the element keyed `key` on the page of a scene.
fn rect(kind: Kind, theme: Theme, key: &str) -> [f32; 4] {
    let d = gallery::dump(&gallery::runtime(Gallery::new(kind, Six::Default, theme)));
    let e = d["elements"]
        .as_array()
        .expect("elements")
        .iter()
        .find(|e| e["key"] == key)
        .unwrap_or_else(|| panic!("no element {key}"));
    let r: Vec<f32> = e["rect"]
        .as_array()
        .expect("rect")
        .iter()
        .map(|v| v.as_f64().expect("a number") as f32)
        .collect();
    [r[0], r[1], r[2], r[3]]
}

/// The 8-bit sRGB of a role (a Rune colour holds linear channels; its hex is what is on screen).
fn srgb8(theme: Theme, role: Colour) -> [f32; 3] {
    let hex = bound::colour(theme, role).hex();
    [1, 3, 5].map(|i| f32::from(u8::from_str_radix(&hex[i..i + 2], 16).expect("hex")))
}

fn near(got: [f32; 3], want: [f32; 3], what: &str) {
    assert!(
        got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 6.0),
        "{what}: {got:?} is not {want:?}"
    );
}

/// `fill` shown at the opacity of the table over `page`.
fn dimmed(fill: [f32; 3], page: [f32; 3]) -> [f32; 3] {
    let a = opacity::DISABLED;
    [0, 1, 2].map(|i| (fill[i] * a + page[i] * (1.0 - a)).round())
}

fn software() -> bool {
    let software = std::env::var("VK_ICD_FILENAMES").is_ok_and(|v| v.contains("swiftshader"));
    if !software {
        assert!(
            std::env::var_os("MELDFRAME_REQUIRE_GPU").is_none(),
            "MELDFRAME_REQUIRE_GPU is set and VK_ICD_FILENAMES names no SwiftShader ICD"
        );
        eprintln!(
            "SKIPPED: VK_ICD_FILENAMES does not name SwiftShader's Vulkan; the pixels are that adapter's"
        );
    }
    software
}

#[test]
fn the_focus_ring_of_every_control_is_the_ring_of_the_tokens_in_both_themes() {
    if !software() {
        return;
    }
    // The ring is `stroke.focus` wide and `stroke.focus-offset` clear of the edge: 2 and 2, so the band is 4 to 2 points left of
    // the box, and its middle is 3 left of it.
    let (offset, width) = (stroke::FOCUS_OFFSET, stroke::FOCUS);
    let (inner, outer) = (offset + 1.0, offset + width + 1.0);
    for theme in Theme::ALL {
        let page = srgb8(theme, Colour::Canvas);
        let ring = srgb8(theme, Colour::Selection);
        for (kind, key, clear_outside) in [
            (Kind::Secondary, "subject", true),
            (Kind::Primary, "subject", true),
            (Kind::Destructive, "subject", true),
            (Kind::Ghost, "subject", true),
            (Kind::Toggle, "subject", true),
            (Kind::Icon, "subject", true),
            // The switch draws the ring around its track, and the field around its box.
            (Kind::Switch, "control", true),
            (Kind::Field, "box", true),
            // A tab's ring is in the gap between two tabs, and the tab before it is what is outside the ring.
            (Kind::Tabs, "tab-activity", false),
        ] {
            let [x, y, _, h] = rect(kind, theme, key);
            let what = format!("{} {}", kind.name(), theme.name());
            let focus = shot(kind, Six::Focus, theme);
            let mid = y + h / 2.0;
            near(
                focus.at(x - (offset + width / 2.0), mid),
                ring,
                &format!("{what}: the ring is the selection colour"),
            );
            if clear_outside {
                near(
                    focus.at(x - outer, mid),
                    page,
                    &format!("{what}: nothing outside the ring"),
                );
            }
            near(
                focus.at(x - inner + 1.0, mid),
                page,
                &format!("{what}: clear of the box for the offset"),
            );
        }
        // And no ring at rest.
        let rest = shot(Kind::Secondary, Six::Default, theme);
        let [x, y, _, h] = rect(Kind::Secondary, theme, "subject");
        near(
            rest.at(x - (offset + width / 2.0), y + h / 2.0),
            page,
            "no ring at rest",
        );
    }
}

#[test]
fn a_disabled_control_is_drawn_at_the_opacity_of_the_table_in_both_themes() {
    if !software() {
        return;
    }
    for theme in Theme::ALL {
        let page = srgb8(theme, Colour::Canvas);
        // Where no text is: 4 points in from the left edge of a button, and 4 in from the right edge of the switch's track (the
        // thumb of an off switch is at the left).
        for (kind, key, fill, from_right) in [
            (Kind::Primary, "subject", Colour::AccentStrong, false),
            (Kind::Destructive, "subject", Colour::DangerStrong, false),
            (Kind::Secondary, "subject", Colour::Control, false),
            (Kind::Switch, "control", Colour::Control, true),
        ] {
            let [x, y, w, h] = rect(kind, theme, key);
            let at = if from_right { x + w - 4.0 } else { x + 4.0 };
            let what = format!("{} {}", kind.name(), theme.name());
            near(
                shot(kind, Six::Default, theme).at(at, y + h / 2.0),
                srgb8(theme, fill),
                &format!("{what} at rest"),
            );
            near(
                shot(kind, Six::Disabled, theme).at(at, y + h / 2.0),
                dimmed(srgb8(theme, fill), page),
                &format!("{what} disabled is the opacity of the table"),
            );
        }
    }
}

#[test]
fn the_selected_tab_and_the_open_tooltip_are_the_roles_of_the_table_in_both_themes() {
    if !software() {
        return;
    }
    for theme in Theme::ALL {
        // The selected tab is filled with `hairline`: 4 points in from its left edge, where no text is.
        let [x, y, _, h] = rect(Kind::Tabs, theme, "tab-design");
        near(
            shot(Kind::Tabs, Six::Default, theme).at(x + 4.0, y + h / 2.0),
            srgb8(theme, Colour::Hairline),
            &format!("the selected tab {}", theme.name()),
        );
        // The tab that is not selected has no fill: the page shows.
        let [x, y, _, h] = rect(Kind::Tabs, theme, "tab-activity");
        near(
            shot(Kind::Tabs, Six::Default, theme).at(x + 4.0, y + h / 2.0),
            srgb8(theme, Colour::Canvas),
            &format!("a tab that is not selected {}", theme.name()),
        );
        // The open tooltip is `surface-raised`: 4 points in from its left edge.
        let scene = Gallery::new(Kind::Tooltip, Six::Hover, theme);
        let d = gallery::dump(&gallery::runtime(scene));
        let tip = d["elements"]
            .as_array()
            .expect("elements")
            .iter()
            .find(|e| e["key"] == "tip-tooltip")
            .expect("the open tooltip is on the page");
        let r: Vec<f32> = tip["rect"]
            .as_array()
            .expect("rect")
            .iter()
            .map(|v| v.as_f64().expect("a number") as f32)
            .collect();
        near(
            shot(Kind::Tooltip, Six::Hover, theme).at(r[0] + 3.0, r[1] + r[3] / 2.0),
            srgb8(theme, Colour::SurfaceRaised),
            &format!("the open tooltip {}", theme.name()),
        );
    }
}

/// The box `[x, y, w, h]` of the element keyed `key` on the page of the scene `kind`, `six`.
fn rect_in(kind: Kind, six: Six, theme: Theme, key: &str) -> [f32; 4] {
    let d = gallery::dump(&gallery::runtime(Gallery::new(kind, six, theme)));
    let e = d["elements"]
        .as_array()
        .expect("elements")
        .iter()
        .find(|e| e["key"] == key)
        .unwrap_or_else(|| panic!("no element {key}"));
    let r: Vec<f32> = e["rect"]
        .as_array()
        .expect("rect")
        .iter()
        .map(|v| v.as_f64().expect("a number") as f32)
        .collect();
    [r[0], r[1], r[2], r[3]]
}

#[test]
fn the_menu_surface_the_highlighted_row_and_the_popover_surface_are_the_roles_of_the_table() {
    if !software() {
        return;
    }
    for theme in Theme::ALL {
        let raised = srgb8(theme, Colour::SurfaceRaised);
        // The menu: the surface in the padding left of a row, and the row under the highlight, 4 points in where no text is.
        let menu = shot(Kind::Menu, Six::Hover, theme);
        let [x, y, _, h] = rect_in(Kind::Menu, Six::Hover, theme, "file-menu");
        near(
            menu.at(x + 2.0, y + h / 2.0),
            raised,
            &format!("the menu surface {}", theme.name()),
        );
        let [x, y, _, h] = rect_in(Kind::Menu, Six::Hover, theme, "duplicate");
        near(
            menu.at(x + 4.0, y + h / 2.0),
            srgb8(theme, Colour::Control),
            &format!("the highlighted row {}", theme.name()),
        );
        // The highlight is a control high: its last pixel row is `control` (at 28 high it would be the surface under it).
        let [x, y, _, _] = rect_in(Kind::Menu, Six::Hover, theme, "duplicate");
        near(
            menu.at(x + 4.0, y + bound::size::CONTROL_LG - 2.0),
            srgb8(theme, Colour::Control),
            &format!("the highlight is 32 high {}", theme.name()),
        );
        let [x, y, _, h] = rect_in(Kind::Menu, Six::Hover, theme, "delete");
        near(
            menu.at(x + 4.0, y + h / 2.0),
            raised,
            &format!("a row that is not highlighted {}", theme.name()),
        );
        // The popover: the surface in its padding.
        let [x, y, _, h] = rect_in(Kind::Popover, Six::Default, theme, "share-content");
        near(
            shot(Kind::Popover, Six::Default, theme).at(x + 3.0, y + h / 2.0),
            raised,
            &format!("the popover surface {}", theme.name()),
        );
    }
}

#[test]
fn the_dialog_panel_and_the_scrim_over_the_page_are_the_tokens_in_both_themes() {
    if !software() {
        return;
    }
    for theme in Theme::ALL {
        let shot = shot(Kind::Dialog, Six::Default, theme);
        let [x, y, _, h] = rect_in(Kind::Dialog, Six::Default, theme, "confirm-dialog");
        near(
            shot.at(x + 3.0, y + h / 2.0),
            srgb8(theme, Colour::Surface),
            &format!("the dialog panel {}", theme.name()),
        );
        // The scrim in a corner of the window, away from the panel and its shadow: the page under the scrim colour.
        let scrim = bound::effect(theme, bound::Effect::Scrim);
        let page = srgb8(theme, Colour::Canvas);
        let under = [0, 1, 2].map(|i| {
            let ink = [scrim.r, scrim.g, scrim.b].map(|v| (v * 255.0).round())[i];
            (page[i] * (1.0 - scrim.a) + ink * scrim.a).round()
        });
        near(
            shot.at(2.0, 2.0),
            under,
            &format!("the scrim over the page {}", theme.name()),
        );
    }
}

#[test]
fn the_focus_ring_of_a_segment_is_the_ring_of_the_tokens_over_the_track_in_both_themes() {
    if !software() {
        return;
    }
    // A segment has no gap to the next, so the band of its ring is over the neighbour on its left, which in the scene is the chosen
    // segment (`control-selected`); it is drawn from the same numbers as the other controls' (2 out, 2 wide).
    let (offset, width) = (stroke::FOCUS_OFFSET, stroke::FOCUS);
    for theme in Theme::ALL {
        let [x, y, _, h] = rect(Kind::Segmented, theme, "scale-2");
        let mid = y + h / 2.0;
        let band = x - (offset + width / 2.0);
        near(
            shot(Kind::Segmented, Six::Focus, theme).at(band, mid),
            srgb8(theme, Colour::Selection),
            &format!("the ring of a segment {}", theme.name()),
        );
        near(
            shot(Kind::Segmented, Six::Default, theme).at(band, mid),
            srgb8(theme, Colour::ControlSelected),
            &format!(
                "no ring at rest, the chosen neighbour shows {}",
                theme.name()
            ),
        );
    }
}
