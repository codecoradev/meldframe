//! The text measurer of the Rune front end (E8.2.3): Rune's own text engine answering the questions the layout core asks
//! through the [`TextMeasurer`] seam (`meldframe_layout::measure`), so that a file is laid out with the sizes the Rune
//! views will draw. The conformance suite of E8.1.7 (`meldframe_layout::conformance`) says how far it is from the
//! reference of the fidelity contract (`docs/fidelity-contract.md` section 6a); the criterion is C2 of
//! `docs/spikes/rune-desktop-spike.md`.
//!
//! The font is the face Rune bundles (Inter, regular, medium and semibold, not the variable face of the reference, so a weight
//! of 700 or more is what Rune makes of it: the conformance run reports the difference and this crate does not hide it). A
//! front end that draws its canvas and exports with one measurer gives the app this one (the seam, "One measurer for drawing
//! and for export"). The crate holds no state: Rune keeps a text system of its own on each thread.

use meldframe_layout::{MAX_MEASURE, TextMeasurer};
use meldframe_protocol::Node;
use rune::TextStyle;

/// Sizes text with Rune: `rune::text::measure` for the font size and weight of the node and the wrap width it is asked, with
/// the line height pinned to whole pixels, then the rounding up to whole pixels that the seam makes the host's job.
/// [`RuneMeasurer::exact`] is the answer before the rounding up of the width and the height.
///
/// The line height is the contract's pin (`docs/fidelity-contract.md` section 6, rule 2, and the seam doc): the height of one
/// measured `M` of the font, rounded up to a whole pixel. Every line of a text is that tall, so a text of `n` lines is `n` times
/// it, as a browser lays out the exported `line-height`. Rune's own line height, 1.25 times the size, is not a whole number of
/// pixels, and `n` lines of it rounded up once are not `n` times the pin.
///
/// There is no `Default`: a measurer is made by [`RuneMeasurer::bundled_fonts_only`], which fixes the fonts, or by
/// [`RuneMeasurer::with_system_fonts`], which says that it does not.
#[derive(Debug, Clone, Copy)]
pub struct RuneMeasurer;

impl RuneMeasurer {
    /// A measurer that uses the fonts Rune bundles and none of the machine's, so that the numbers are the same on every
    /// machine. It switches the system fonts off for the whole process (`rune::text::set_system_fonts`), as the headless
    /// tests of the desktop shell do.
    pub fn bundled_fonts_only() -> RuneMeasurer {
        rune::text::set_system_fonts(false);
        RuneMeasurer
    }

    /// A measurer that also uses the machine's fonts (an emoji or a CJK fallback, or a font the machine has under the name of
    /// the bundled one), so its numbers depend on the machine. It switches the system fonts on for the whole process. For a
    /// comparison with [`RuneMeasurer::bundled_fonts_only`] and for a front end that wants the fallback, never for a record.
    pub fn with_system_fonts() -> RuneMeasurer {
        rune::text::set_system_fonts(true);
        RuneMeasurer
    }

    /// The size Rune lays the text out at, in pixels, before the rounding up: 0 by 0 for a font size that is not a positive
    /// number, and never above [`MAX_MEASURE`]. An empty text is one space, as the stub and the browser host measure it. A
    /// wrap width that is not a number is no wrapping; a negative one is 0, the widest unbreakable run.
    pub fn exact(&self, node: &Node, wrap_w: Option<f64>) -> (f64, f64) {
        let size = node.font_size;
        if !(size.is_finite() && size > 0.0) {
            return (0.0, 0.0);
        }
        let style = pinned_style(size, node.font_weight);
        let shown = drawn_text(&node.text);
        let text = if shown.is_empty() { " " } else { &*shown };
        let wrap = wrap_w
            .filter(|w| w.is_finite())
            .map(|w| w.clamp(0.0, MAX_MEASURE) as f32);
        let (w, h) = rune::text::measure(text, &[], style, wrap);
        (size_of(f64::from(w)), size_of(f64::from(h)))
    }
}

/// The style a text of `size` and `weight` is measured and drawn with: Rune's face at that size and weight with the line height
/// pinned to a whole pixel, the height of one measured `M` rounded up (see [`RuneMeasurer`]). The size is the node's own, as the
/// measurer has always measured it, held only to `..=`[`MAX_MEASURE`]: a size under a pixel is measured and drawn at that size (the
/// model refuses one, `fontSize` is at least 1, and the web canvas hands the size to its text engine as it is, so nothing is
/// special about a pixel), so the boxes of a file do not depend on this function. A size that is not a positive number has no text at
/// all (the measurer answers 0 by 0 and the canvas draws none); it gets the smallest positive size here so that the style is a
/// style. The measurer and the canvas ask this one function, so the box the layout sized and the lines the canvas draws in it cannot
/// disagree about a line. The pin is remembered for each size and weight, since a scene of thousands of texts has a handful of them.
pub fn pinned_style(size: f64, weight: u16) -> TextStyle {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static PINS: RefCell<HashMap<(u32, u16), f32>> = RefCell::new(HashMap::new());
    }
    let size = if size.is_finite() && size > 0.0 {
        size.min(MAX_MEASURE).max(f64::from(f32::MIN_POSITIVE)) as f32
    } else {
        f32::MIN_POSITIVE
    };
    let base = TextStyle::new(size, f32::from(weight));
    let line = PINS.with(|pins| {
        let mut pins = pins.borrow_mut();
        if pins.len() >= PIN_CACHE {
            pins.clear();
        }
        *pins
            .entry((size.to_bits(), weight))
            .or_insert_with(|| rune::text::measure("M", &[], base, None).1.ceil().max(1.0))
    });
    base.lh(line)
}

/// How many (size, weight) pairs [`pinned_style`] remembers before it forgets them all: a file can hold any number of sizes.
const PIN_CACHE: usize = 512;

/// The most characters of a text that are measured and drawn: the file's own limit (`Limits::max_text`) is 20,000, so this
/// only bounds what a host that bypasses the checks could hand over.
pub const MAX_DRAWN_CHARS: usize = 20_000;

/// The text of a node as it is measured and drawn: the control characters other than the line break and the tab are left out (a NUL or an
/// escape draws as a box or breaks a run in some engines, and nothing about a design needs one), and no more than
/// [`MAX_DRAWN_CHARS`] characters are kept. Everything else is the file's own text, bidirectional controls and zero width
/// characters included: a text of a design is content, a right to left text needs them, and what they reorder is only the text
/// of the one element that shows it.
pub fn drawn_text(text: &str) -> std::borrow::Cow<'_, str> {
    // The controls only: `meldframe_text::is_hidden_text` also holds the format characters, which a design's text keeps.
    let keep = |c: char| c == '\n' || c == '\t' || !meldframe_text::is_control_char(c);
    if text.chars().count() <= MAX_DRAWN_CHARS && text.chars().all(keep) {
        return std::borrow::Cow::Borrowed(text);
    }
    std::borrow::Cow::Owned(
        text.chars()
            .filter(|c| keep(*c))
            .take(MAX_DRAWN_CHARS)
            .collect(),
    )
}

/// A number as one side of a size: not a number is 0, and the largest a host may answer is the cap.
fn size_of(v: f64) -> f64 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(0.0, MAX_MEASURE)
    }
}

impl TextMeasurer for RuneMeasurer {
    fn measure(&self, node: &Node, wrap_w: Option<f64>) -> (f64, f64) {
        let (w, h) = self.exact(node, wrap_w);
        (size_of(w.ceil()), size_of(h.ceil()))
    }
}
