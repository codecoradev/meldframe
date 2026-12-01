//! The token table as a `rune_kit::Kit` (E8.3.1): what the components of the kit read is the table, in both themes, and the
//! numbers the kit fixes in its own code for the focus ring are the numbers of the table.

use meldframe_ui_rune::bound::{self, Colour, Effect, Theme, duration, radius, size, stroke};
use rune_kit::ControlSize;

fn hex6(c: rune::Color) -> String {
    c.hex()[..7].to_owned()
}

#[test]
fn the_kit_reads_the_roles_of_the_table_in_both_themes() {
    for theme in Theme::ALL {
        let k = bound::kit(theme);
        assert_eq!(k.dark, theme == Theme::Dark);
        let want = |role: Colour| role.value(theme).to_owned();
        assert_eq!(
            hex6(k.c.border_focus),
            want(Colour::Selection),
            "the focus ring is the selection colour"
        );
        assert_eq!(hex6(k.c.text_base), want(Colour::Text));
        assert_eq!(hex6(k.c.bg_button_neutral), want(Colour::Control));
        assert_eq!(hex6(k.c.bg_accent), want(Colour::AccentStrong));
        assert_eq!(hex6(k.c.page), want(Colour::Canvas));
        assert_eq!(hex6(k.c.danger.bg), want(Colour::DangerBg));
        assert_eq!(k.c.scrim, bound::effect(theme, Effect::Scrim));
    }
}

#[test]
fn the_radii_the_sizes_and_the_type_come_from_the_table() {
    let k = bound::kit(Theme::Dark);
    assert_eq!(
        (k.radius.xs, k.radius.sm, k.radius.md, k.radius.lg),
        (radius::XS, radius::SM, radius::MD, radius::LG)
    );
    let buttons = k.metrics.button.expect("the kit sets its own buttons");
    let squares = k.metrics.icon_button.expect("and its own icon buttons");
    for (control, height) in [
        (ControlSize::Regular, size::CONTROL_MD),
        (ControlSize::Large, size::CONTROL_LG),
        (ControlSize::ExtraLarge, size::CONTROL_WIDE),
    ] {
        assert_eq!(buttons.get(control).height, height, "{control:?}");
    }
    for (control, side) in [
        (ControlSize::Mini, size::CONTROL_SM),
        (ControlSize::Small, size::CONTROL_MD),
        (ControlSize::Regular, size::CONTROL_LG),
        (ControlSize::Large, size::CONTROL_XL),
    ] {
        assert_eq!(squares.get(control).size, side, "{control:?}");
    }
    for control in [
        ControlSize::Mini,
        ControlSize::Small,
        ControlSize::Regular,
        ControlSize::Large,
        ControlSize::ExtraLarge,
    ] {
        assert!(
            buttons.get(control).height >= size::CONTROL_SM,
            "a hit area is 24 or more: {control:?}"
        );
        assert!(squares.get(control).size >= size::CONTROL_SM, "{control:?}");
    }
    let field = k.metrics.field.expect("and its own field");
    assert_eq!(
        (field.height, field.focus_width, field.focus_offset),
        (size::CONTROL_LG, stroke::FOCUS, stroke::FOCUS_OFFSET)
    );
    assert_eq!(k.ty.ui_medium, bound::label());
    assert_eq!(k.ty.mono, bound::mono());
}

#[test]
fn motion_follows_the_durations_and_nothing_but_the_three_overlays_casts_a_shadow() {
    let k = bound::kit(Theme::Dark);
    for (spring, ms) in [
        (k.motion.control, duration::FAST),
        (k.motion.overlay, duration::BASE),
        (k.motion.disclosure, duration::SLOW),
    ] {
        assert_eq!((spring.duration * 1000.0).round(), ms);
        assert_eq!(spring.bounce, 0.0);
    }
    for (layers, name) in [
        (&k.elevation.raised, "raised"),
        (&k.elevation.button_neutral, "button"),
        (&k.elevation.button_contrast, "contrast button"),
        (&k.elevation.elements, "elements"),
        (&k.elevation.switch_on, "switch on"),
        (&k.elevation.switch_off, "switch off"),
        (&k.elevation.knob, "knob"),
    ] {
        assert!(layers.is_empty(), "{name} casts no shadow");
    }
    assert_eq!(k.elevation.floating.len(), 1);
    assert_eq!(k.elevation.md.len(), 1);
    assert_eq!(k.elevation.overlay.len(), 1);
    assert_eq!(
        k.elevation.input().len(),
        1,
        "a field's edge is one hairline ring"
    );
}

// What this file does not hold: the 2 point focus ring that Rune's kit draws on a button and a switch, and the half opacity it
// dims a disabled control with, are numbers written in the pinned kit's own source (`controls/actions.rs`, `controls/switch.rs`
// and `Kit::disabled_dim` in `tokens/kit.rs`), and the kit has no public way to read or set them, so no test of the kit's values
// can see a bump of Rune change them. `tests/pixels.rs` reads both in the pixels of a render against `stroke.focus`,
// `stroke.focus-offset` and `opacity.disabled`, and is what a bump of the revision (decision 46) must run.

/// The shell builds the kit once for the frame and the controls borrow it: `shared_kit` hands out the same kit each time, one
/// for each theme, and it is the kit `kit` builds. (A kit built on every view parses about ninety colours each time.)
#[test]
fn the_shared_kit_is_built_once_for_each_theme_and_is_the_kit_of_the_table() {
    for theme in Theme::ALL {
        let (a, b) = (bound::shared_kit(theme), bound::shared_kit(theme));
        assert!(std::rc::Rc::ptr_eq(&a, &b), "{}: one kit", theme.name());
        let fresh = bound::kit(theme);
        assert_eq!(a.dark, fresh.dark);
        assert_eq!(hex6(a.c.border_focus), hex6(fresh.c.border_focus));
        assert_eq!(a.radius.md, fresh.radius.md);
    }
    assert!(!std::rc::Rc::ptr_eq(
        &bound::shared_kit(Theme::Dark),
        &bound::shared_kit(Theme::Light)
    ));
}
