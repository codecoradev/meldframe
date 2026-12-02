//! The small pieces the views share (E8.3.5): the swatch of a colour and the words for a name that is nothing, for a count and for a size.

use meldframe_ui_rune::bound::{self, Theme};
use meldframe_ui_rune::controls::swatch;
use meldframe_ui_rune::words::{NO_NAME, name_of, plural, size_text, size_text_u64};
use rune::{Color, Cx, El, Env, Runtime, col};

/// A colour of a file written with the given hex digits (the source holds no colour literal, U4).
fn h(digits: &str) -> String {
    format!("#{digits}")
}

fn swatches(colours: &[&str]) -> Vec<rune::ElementInfo> {
    thread_local! {
        static COLOURS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    fn page(_: &(), _: &mut Cx<()>) -> El {
        let edge = bound::colour(Theme::Dark, bound::Colour::Border);
        COLOURS.with(|c| {
            c.borrow()
                .iter()
                .fold(col(), |r, s| r.child(swatch(s, edge)))
        })
    }
    COLOURS.set(colours.iter().map(|s| (*s).to_owned()).collect());
    let mut rt = Runtime::new((), page, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.elements()
        .into_iter()
        // Rune renames the later of equal keys among siblings (`swatch#dup1`).
        .filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("swatch")))
        .collect()
}

#[test]
fn a_swatch_is_the_colour_it_is_given_a_step_of_space_square_and_nothing_for_a_text_that_is_not_one()
 {
    let accent = bound::colour(Theme::Dark, bound::Colour::Accent).hex();
    let six = accent[..7].to_owned();
    let s = swatches(&[&six, &format!("{six}80"), "none", "red", "", &h("abcd")]);
    assert_eq!(s.len(), 6);
    assert_eq!(
        s[5].fill.hex(),
        meldframe_ui_rune::controls::drawable(&h("aabbccdd"))
            .unwrap()
            .hex()
    );
    assert_eq!(s[0].fill.hex(), format!("{six}ff"));
    assert_eq!(s[1].fill.hex(), format!("{six}80"));
    for e in &s[2..5] {
        assert_eq!(
            e.fill.hex(),
            Color::TRANSPARENT.hex(),
            "a text that is not a hex colour draws nothing"
        );
    }
    for e in &s {
        assert_eq!((e.rect[2], e.rect[3]), (bound::space::S4, bound::space::S4));
        assert!(e.border_color.is_some(), "it has an edge");
    }
}

#[test]
fn the_forms_the_core_takes_for_a_colour_are_drawn_and_a_text_that_is_not_one_is_not() {
    use meldframe_ui_rune::controls::drawable;
    // Three digits are six and four digits are eight, each written twice, as in CSS.
    let long = drawable(&h("aabbcc")).expect("six digits");
    assert_eq!(drawable(&h("abc")), Some(long));
    assert_eq!(
        drawable(&format!(" {} ", h("abc"))),
        Some(long),
        "spaces around it do not matter"
    );
    let alpha = drawable(&h("aabbccdd")).expect("eight digits");
    assert_eq!(drawable(&h("abcd")), Some(alpha));
    assert_ne!(alpha, long);
    for not in [
        "",
        "#",
        "#ab",
        &h("abcde"),
        "abc",
        "none",
        "red",
        "#ggg",
        "#abcg",
        "#\u{e9}\u{e9}\u{e9}\u{e9}",
    ] {
        assert_eq!(drawable(not), None, "{not:?}");
    }
}

#[test]
fn a_name_that_is_nothing_is_the_one_word_and_a_name_is_itself() {
    // The web client's word for a name that is nothing.
    assert_eq!(name_of(""), "(no name)");
    assert_eq!(NO_NAME, name_of(""));
    assert_eq!(name_of("color/bg"), "color/bg");
    assert_eq!(
        name_of(" "),
        " ",
        "a name of spaces is the app layer's to make safe, not this word's"
    );
}

#[test]
fn a_count_has_its_noun_in_the_singular_for_one_and_commas_between_thousands() {
    for (n, want) in [
        (0, "0 uses"),
        (1, "1 use"),
        (2, "2 uses"),
        (999, "999 uses"),
        (1000, "1,000 uses"),
        (5000, "5,000 uses"),
        (1_234_567, "1,234,567 uses"),
    ] {
        assert_eq!(plural(n, "use", "uses"), want);
    }
    assert_eq!(plural(1, "alias", "aliases"), "1 alias");
}

#[test]
fn a_size_is_in_bytes_then_tenths_of_a_kib_or_mib_and_a_size_that_is_not_known_is_said() {
    for (bytes, want) in [
        (None, "Unknown size"),
        (Some(0), "0 bytes"),
        (Some(1), "1 byte"),
        (Some(1023), "1023 bytes"),
        (Some(1024), "1.0 KiB"),
        (Some(1536), "1.5 KiB"),
        // 10,235 KiB rounds to the next tenth, and 1,024.0 KiB reads as 1.0 MiB.
        (Some(1024 * 1024 - 1), "1.0 MiB"),
        (Some(3 * 1024 * 1024 + 512 * 1024), "3.5 MiB"),
    ] {
        assert_eq!(size_text(bytes), want, "{bytes:?}");
    }
}

#[test]
fn a_size_larger_than_a_machine_word_can_multiply_is_still_said() {
    // The rounding multiplies by ten: on wasm32 a `usize` of about 429 MB and more used to overflow there, and a file the dialog refuses
    // as too large can be of any size.
    assert_eq!(
        size_text(Some(usize::MAX)),
        size_text_u64(Some(usize::MAX as u64))
    );
    assert_eq!(size_text_u64(Some(u64::MAX)), "17592186044416.0 MiB");
    assert_eq!(
        size_text_u64(Some(u64::MAX / 10 + 1)),
        "1759218604441.6 MiB"
    );
    // The sizes on both sides of the old limit of a 32 bit word (429,496,729 bytes times ten).
    assert_eq!(size_text_u64(Some(429_496_729)), "409.6 MiB");
    assert_eq!(size_text_u64(Some(429_496_730)), "409.6 MiB");
    assert_eq!(size_text_u64(Some(u32::MAX as u64)), "4096.0 MiB");
    assert_eq!(size_text_u64(None), "Unknown size");
    assert_eq!(size_text_u64(Some(1536)), size_text(Some(1536)));
}

#[test]
fn a_size_exactly_half_a_tenth_rounds_up_and_the_sizes_beside_it_round_to_their_own_side() {
    // 1,280 bytes are 1.25 KiB, and 1,310,720 bytes are 1.25 MiB: a tie between 1.2 and 1.3, which rounds up.
    for (bytes, want) in [
        (1279, "1.2 KiB"),
        (1280, "1.3 KiB"),
        (1281, "1.3 KiB"),
        (1_310_719, "1.2 MiB"),
        (1_310_720, "1.3 MiB"),
        (1_310_721, "1.3 MiB"),
    ] {
        assert_eq!(size_text(Some(bytes)), want, "{bytes}");
        assert_eq!(size_text_u64(Some(bytes as u64)), want, "{bytes}");
    }
}
