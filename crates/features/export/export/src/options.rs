//! What an export is asked for: the style language, the options and the byte limit.

use meldframe_layout::TextMeasurer;
use meldframe_render::ModeChoice;

/// The most bytes an export may have (HTML and stylesheet together) unless the caller asks for another limit.
pub const MAX_OUTPUT_BYTES: usize = 256 * 1024;

/// The style language of the export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// One rule per node, `[data-node="<id>"]{...}`, inline in the document.
    Css,
    /// Tailwind v4 utilities on each element, arbitrary values where the contract names no utility.
    Tailwind,
}

/// What an export is asked for.
#[allow(missing_debug_implementations)]
pub struct ExportOptions<'a> {
    pub format: Format,
    /// The mode picked for each collection (view state, as on the canvas); the others show their default mode.
    pub modes: ModeChoice,
    /// Measures text: pinned into the CSS as `min-width` and `line-height` (rule G4).
    pub measurer: &'a dyn TextMeasurer,
    /// The measurer is an estimate, not the font the browser uses (the stub of a server): the report then carries
    /// `text_size_estimated` when a text box takes its size from the measurer. Off by default; a caller that
    /// measures with the page's fonts leaves it off.
    pub estimated_text: bool,
    /// Where the font file is, relative to the document.
    pub font_href: String,
    /// Where the stylesheet is, relative to the document ([`Format::Tailwind`] only).
    pub css_href: String,
    /// A prefix for the asset id in `url(...)`; the ids the document uses are in [`Report::assets`].
    pub asset_base: String,
    /// The most bytes of HTML and stylesheet together; more is [`ExportError::TooLarge`].
    pub max_bytes: usize,
}

impl<'a> ExportOptions<'a> {
    pub fn new(format: Format, measurer: &'a dyn TextMeasurer) -> Self {
        ExportOptions {
            format,
            modes: ModeChoice::default(),
            measurer,
            estimated_text: false,
            font_href: "inter.woff2".into(),
            css_href: "meldframe.css".into(),
            asset_base: "assets/".into(),
            max_bytes: MAX_OUTPUT_BYTES,
        }
    }

    pub fn modes(mut self, modes: ModeChoice) -> Self {
        self.modes = modes;
        self
    }

    /// Say whether the measurer is an estimate (see [`ExportOptions::estimated_text`]).
    pub fn estimated_text(mut self, on: bool) -> Self {
        self.estimated_text = on;
        self
    }
}
