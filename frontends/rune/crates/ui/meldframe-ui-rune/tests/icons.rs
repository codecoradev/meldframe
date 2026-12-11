//! The glyphs of the editor's chrome (`meldframe_ui_rune::icons`): each is drawn on the 16 point grid in the ink of its control with the
//! `icon` stroke of the token table, and has a name of its own, so that the toolkit caches one drawing for each.

use meldframe_ui_rune::bound::stroke;
use meldframe_ui_rune::icons::ALL;
use std::collections::HashSet;

#[test]
fn every_glyph_is_on_the_16_point_grid_and_has_a_name_of_its_own() {
    let mut names = HashSet::new();
    for icon in ALL {
        assert_eq!(icon.view, 16.0, "{}: the grid", icon.name);
        assert!(icon.name.starts_with("meldframe-"), "{}", icon.name);
        assert!(names.insert(icon.name), "{}: a name used twice", icon.name);
        assert!(!icon.body.is_empty(), "{}: it draws something", icon.name);
    }
    assert_eq!(names.len(), 13);
}

#[test]
fn a_stroke_is_the_icon_token_in_the_ink_of_the_control_and_a_fill_is_never_a_colour_of_its_own() {
    let width = format!("stroke-width=\"{}\"", stroke::ICON);
    for icon in ALL {
        // The ink is `currentColor` wherever a colour is named, so a button's own state colours reach the glyph.
        assert!(
            !icon.body.contains('#') && !icon.body.contains("rgb"),
            "{}: names no colour of its own",
            icon.name
        );
        for part in icon.body.split('<').filter(|p| p.contains("stroke=")) {
            assert!(
                part.contains("stroke=\"currentColor\""),
                "{}: {part}",
                icon.name
            );
            assert!(
                part.contains(&width),
                "{}: the stroke is the icon token ({width}): {part}",
                icon.name
            );
        }
        for part in icon.body.split('<').filter(|p| p.contains("fill=")) {
            assert!(
                part.contains("fill=\"none\"") || part.contains("fill=\"currentColor\""),
                "{}: {part}",
                icon.name
            );
        }
    }
}
