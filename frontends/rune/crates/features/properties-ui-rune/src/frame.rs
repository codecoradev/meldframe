//! The Position and Size sections: where the node is and how big, and how its width and height are sized (fixed, hug or fill)
//! with the notes that say a choice has no effect where the node is.

use crate::ctx::{Ctx, Opts};
use crate::section::{pair, section};
use crate::segmented::segmented;
use crate::words::{POSITION_NOTE, SIZE_MODES, note, round2};
use meldframe_app_model::{Axis, Property, TextField};
use meldframe_ui_rune::bound::{Colour as C, space};
use rune::{El, col};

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

/// Size: W and H, and the sizing of each axis.
pub(crate) fn size<S: 'static>(ctx: &Ctx<S>) -> El {
    let p = ctx.p;
    let fields = pair(
        "size-fields",
        vec![
            ctx.typed("w", "Width", round2(p.w), TextField::W {}, Opts::default()),
            ctx.typed("h", "Height", round2(p.h), TextField::H {}, Opts::default()),
        ],
    );
    let mut modes = col().key("size-modes").w_full().gap(space::S2);
    for (key, label, axis, now) in [
        ("sw", "Width sizing", Axis::Width, p.sw),
        ("sh", "Height sizing", Axis::Height, p.sh),
    ] {
        let options = SIZE_MODES.map(|(_, name)| (name, name));
        let at = SIZE_MODES.iter().position(|(m, _)| *m == now).unwrap_or(0);
        modes = modes
            .child(ctx.label(label, C::TextMuted).key(format!("{key}-caption")))
            .child(segmented(
                ctx,
                key,
                label,
                &options,
                at,
                ctx.choose(at, move |i| Property::Sizing {
                    axis,
                    mode: SIZE_MODES[i].0,
                }),
            ));
    }
    for (i, n) in p.notes.iter().enumerate() {
        modes = modes.child(
            ctx.label(note(n), C::TextMuted)
                .key(format!("prop-note-{i}"))
                .role("note"),
        );
    }
    section(ctx, "section-size", "Size", vec![fields, modes])
}
