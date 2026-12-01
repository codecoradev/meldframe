//! The Position and Size sections: where the node is and how big.

use crate::ctx::{Ctx, Opts};
use crate::section::{pair, section};
use crate::words::{POSITION_NOTE, round2};
use meldframe_app_model::TextField;
use meldframe_ui_rune::bound::Colour as C;
use rune::El;

/// Position: X and Y. While the layout decides them (`position_locked`) the fields show where the node is drawn and take no
/// edit, and one note under them says why; the group carries the note as its description.
pub(crate) fn position<S: 'static>(ctx: &Ctx<S>) -> El {
    let p = ctx.p;
    let locked = p.position_locked;
    let o = Opts {
        disabled: locked,
        ..Opts::default()
    };
    let mut body = vec![pair(
        "position-fields",
        vec![
            ctx.typed("x", "X", round2(p.x), TextField::X {}, o),
            ctx.typed("y", "Y", round2(p.y), TextField::Y {}, o),
        ],
    )];
    if locked {
        body.push(
            ctx.label(POSITION_NOTE, C::TextMuted)
                .key("prop-position-note"),
        );
    }
    let s = section(ctx, "section-position", "Position", body);
    if locked {
        s.description(POSITION_NOTE)
    } else {
        s
    }
}

/// Size: W and H.
pub(crate) fn size<S: 'static>(ctx: &Ctx<S>) -> El {
    let p = ctx.p;
    let fields = pair(
        "size-fields",
        vec![
            ctx.typed("w", "Width", round2(p.w), TextField::W {}, Opts::default()),
            ctx.typed("h", "Height", round2(p.h), TextField::H {}, Opts::default()),
        ],
    );
    section(ctx, "section-size", "Size", vec![fields])
}
