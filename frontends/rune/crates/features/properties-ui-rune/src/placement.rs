//! The Margin section: the margin on each side and whether the node leaves the flow of an auto layout parent (absolute). The
//! app layer says when the section is there (`sections.placement`).

use crate::ctx::{Ctx, Opts};
use crate::section::{pair, section};
use crate::words::{SIDES, round2, side_of};
use meldframe_app_model::{Property, TextField};
use rune::El;

pub(crate) fn placement<S: 'static>(ctx: &Ctx<S>) -> El {
    let p = ctx.p;
    let sides = SIDES
        .iter()
        .map(|&(side, key)| {
            ctx.typed(
                &format!("margin-{key}"),
                &format!("Margin {key}"),
                round2(side_of(&p.margin, side)),
                TextField::Margin { side },
                Opts::default(),
            )
        })
        .collect();
    let absolute = ctx.switch(
        "prop-absolute",
        "Absolute position",
        p.absolute,
        Property::Absolute,
    );
    section(
        ctx,
        "section-margin",
        "Margin",
        vec![pair("margin-sides", sides), absolute],
    )
}
