//! What the canvas and its overlay are drawn with: the colours and strokes of the token table through `meldframe_ui_rune::bound`
//! (U4), the same roles the web client's overlay (`apps/web/src/canvas/overlayview.ts`) reads. The two alphas are that file's own
//! constants (`HOVER_ALPHA`, `DRAFT_FILL_ALPHA`): the table has no role for them.

use meldframe_ui_rune::bound::{self, Theme};
use rune::Color;

/// How opaque the hover outline is: a hint under the selection box, not a second selection.
pub const HOVER_ALPHA: f32 = 0.6;

/// How opaque the inside of the marquee is, and of the box a draw or a resize would leave.
pub const DRAFT_FILL_ALPHA: f32 = 0.12;

/// The page colour behind the scene, in `theme`'s table.
pub fn page(theme: Theme) -> Color {
    bound::colour(theme, bound::Colour::Canvas)
}

/// The selection outline, the handle outlines, the hover outline and the outline of a box that follows the pointer.
pub fn selection(theme: Theme) -> Color {
    bound::colour(theme, bound::Colour::Selection)
}

/// The inside of a handle square.
pub fn handle(theme: Theme) -> Color {
    bound::colour(theme, bound::Colour::OnAccent)
}

/// The accent: the inside of the marquee and the insertion line.
pub fn accent(theme: Theme) -> Color {
    bound::colour(theme, bound::Colour::Accent)
}

/// The width of the line of the selection box, the hover outline and the outline of a box that follows the pointer.
pub const STROKE: f32 = bound::stroke::SELECTION;

/// The thickness of the insertion line of a drop in a flow. A line that is longer than it is thick keeps its length from the
/// app layer; only the thickness is a design value.
pub const INSERTION_THICKNESS: f32 = bound::stroke::FOCUS;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_overlay_reads_the_roles_and_strokes_the_web_overlay_reads() {
        use bound::Colour;
        for theme in [Theme::Dark, Theme::Light] {
            let table = |role: Colour| role.value(theme).to_owned();
            let hex = |c: Color| c.hex()[..7].to_owned();
            assert_eq!(hex(page(theme)), table(Colour::Canvas));
            assert_eq!(hex(selection(theme)), table(Colour::Selection));
            assert_eq!(hex(accent(theme)), table(Colour::Accent));
            assert_eq!(hex(handle(theme)), table(Colour::OnAccent));
        }
        assert_eq!(
            (STROKE, INSERTION_THICKNESS),
            (bound::stroke::SELECTION, bound::stroke::FOCUS)
        );
    }
}
