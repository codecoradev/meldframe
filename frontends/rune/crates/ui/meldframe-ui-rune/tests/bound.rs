//! The tokens bound to Rune values equal the token table of `meldframe-ui` (E8.3.1, U4): every colour of both themes, every
//! translucent role and shadow, the type scale and the durations.

use meldframe_ui::tokens::{self, Colour, Effect, Theme};
use meldframe_ui_rune::bound;

/// `#rrggbb` of a bound colour, with the alpha left out.
fn rgb_hex(c: rune::Color) -> String {
    c.hex()[..7].to_owned()
}

#[test]
fn every_bound_colour_is_the_colour_of_the_table_in_both_themes() {
    for theme in Theme::ALL {
        for role in Colour::ALL {
            let bound = bound::colour(theme, *role);
            assert_eq!(
                rgb_hex(bound),
                role.value(theme),
                "{} in {}",
                role.name(),
                theme.name()
            );
            assert_eq!(bound.a, 1.0, "{} is opaque", role.name());
        }
    }
}

#[test]
fn every_translucent_role_binds_to_its_colour_or_its_shadow() {
    for theme in Theme::ALL {
        for role in Effect::ALL {
            let value = role.value(theme);
            let what = format!("{} in {}", role.name(), theme.name());
            if value.contains("px") {
                let shadow = bound::shadow(theme, *role)
                    .unwrap_or_else(|| panic!("{what} is a shadow: {value}"));
                assert_eq!(
                    bound::effect(theme, *role),
                    rune::Color::TRANSPARENT,
                    "{what} has no colour of its own"
                );
                let (x, rest) = value.split_once(' ').expect("x");
                let (y, rest) = rest.split_once(' ').expect("y");
                let (blur, colour) = rest.split_once(' ').expect("blur");
                let px = |s: &str| s.trim_end_matches("px").parse::<f32>().expect("a length");
                assert_eq!(
                    (shadow.x, shadow.y, shadow.blur),
                    (px(x), px(y), px(blur)),
                    "{what}"
                );
                assert!((shadow.color.a - alpha_of(colour)).abs() < 1e-6, "{what}");
                assert!(!shadow.inset && shadow.spread == 0.0, "{what}");
            } else {
                assert!(
                    bound::shadow(theme, *role).is_none(),
                    "{what} is not a shadow"
                );
                let c = bound::effect(theme, *role);
                assert!(
                    (c.a - alpha_of(value)).abs() < 1e-6,
                    "{what}: alpha {}",
                    c.a
                );
                if let Some(hex) = value.strip_prefix('#') {
                    assert_eq!(rgb_hex(c), format!("#{hex}"), "{what}");
                } else {
                    let channels: Vec<u8> = value[5..value.len() - 1]
                        .split(',')
                        .take(3)
                        .map(|v| v.trim().parse().expect("channel"))
                        .collect();
                    assert_eq!(
                        rgb_hex(c),
                        format!("#{:02x}{:02x}{:02x}", channels[0], channels[1], channels[2]),
                        "{what}"
                    );
                }
            }
        }
    }
}

/// The alpha a value of the table says: the last number of an `rgba(...)`, one for a plain hex.
fn alpha_of(value: &str) -> f32 {
    match value.rfind('(') {
        Some(at) => value[at..]
            .trim_end_matches(')')
            .rsplit(',')
            .next()
            .expect("alpha")
            .trim()
            .parse()
            .expect("number"),
        None => 1.0,
    }
}

#[test]
fn the_type_styles_come_from_the_scale() {
    let label = bound::label();
    assert_eq!(
        (label.size, label.weight),
        (tokens::font_size::SMALL, tokens::font_weight::MEDIUM)
    );
    let strong = bound::label_strong();
    assert_eq!(
        (strong.size, strong.weight),
        (tokens::font_size::SMALL, tokens::font_weight::SEMIBOLD)
    );
    let caption = bound::caption();
    assert_eq!(
        (caption.size, caption.weight),
        (tokens::font_size::CAPTION, tokens::font_weight::BOLD)
    );
    for style in [label, strong, caption, bound::mono()] {
        let ratio = style.line_height / style.size;
        assert!(
            (ratio - tokens::line_height::BODY).abs() < 0.05,
            "line height {} on {}",
            style.line_height,
            style.size
        );
    }
    assert_eq!(bound::mono().family, rune::Family::Mono);
    assert_eq!(bound::label().family, rune::Family::Sans);
}

#[test]
fn the_durations_are_the_milliseconds_of_the_table() {
    for (name, ms) in tokens::duration::ALL {
        let d = bound::duration_of(*ms);
        assert_eq!(d.as_millis() as f32, *ms, "duration.{name}");
    }
}

#[test]
fn the_scales_a_control_reads_are_the_table_itself() {
    assert_eq!(bound::size::CONTROL_LG, 32.0);
    assert_eq!(bound::radius::MD, 8.0);
    assert_eq!(bound::stroke::FOCUS, 2.0);
    assert_eq!(bound::opacity::DISABLED, 0.5);
    for (a, b) in [
        (bound::space::ALL, tokens::space::ALL),
        (bound::size::ALL, tokens::size::ALL),
    ] {
        assert_eq!(a, b);
    }
}
