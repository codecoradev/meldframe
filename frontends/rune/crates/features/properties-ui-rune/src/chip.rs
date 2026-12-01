//! The chip of a field that is bound to a variable: the variable's name (made safe to show by the app layer), what it comes to
//! now, and a button that detaches it. A variable that another actor removed keeps the binding and says so.

use crate::ctx::Ctx;
use crate::swatch::swatch;
use meldframe_app::variables::variables_panel::field_name as bind_key;
use meldframe_app_model::{Action, BindField, FieldBinding};
use meldframe_ui_rune::bound::{
    Colour as C, font_size, font_weight, radius, size, space, text_style,
};
use meldframe_ui_rune::controls::IconButton;
use rune::{El, Tx, col, row, text};

/// The chip of `field`: `caption` over it (empty for none), `value` as the field has it, and a swatch of `swatch_of` when the field is a
/// colour. Detach sends `Action::BindProperty` with no variable.
pub(crate) fn chip<S: 'static>(
    ctx: &Ctx<S>,
    field: BindField,
    caption: &str,
    b: &FieldBinding,
    value: &str,
    swatch_of: Option<&str>,
) -> El {
    let key = bind_key(field);
    let (fill, ink) = if b.missing {
        (C::DangerBg, C::DangerText)
    } else {
        (C::ChipBg, C::ChipText)
    };
    let name = if b.missing {
        format!("{} (removed)", b.name)
    } else {
        b.name.clone()
    };
    let font = |w| text_style(font_size::SMALL, w);
    let detach = {
        let (send, id) = (ctx.sender(), ctx.p.id.clone());
        IconButton::new("detach", format!("Detach {}", b.name), ctx.kit.glyph.close)
            .size(rune_kit::ControlSize::Mini)
            .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                if let Some(send) = &send {
                    send(
                        s,
                        Action::BindProperty {
                            id: id.clone(),
                            field,
                            variable: None,
                        },
                    );
                }
                // The chip goes away with the binding: the focus goes to the field that takes its place.
                tx.focus(format!("prop-{key}"), false);
            })
            .build(ctx.kit)
            .key(format!("prop-{key}-detach"))
    };
    let mut chip = row()
        .key(format!("prop-{key}-bound"))
        .role("group")
        .label(format!("{} bound to {}", field_name(caption, key), b.name))
        .w_full()
        .h(size::CONTROL_LG)
        .px(space::S3)
        .gap(space::S2)
        .items_center()
        .radius(radius::MD)
        .fill(ctx.c(fill));
    if let Some(colour) = swatch_of {
        chip = chip.child(swatch(ctx, colour));
    }
    chip = chip
        .child(
            text(name)
                .key("name")
                .font(font(font_weight::MEDIUM))
                .color(ctx.c(ink))
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            text(value.to_owned())
                .key("value")
                .font(font(font_weight::REGULAR))
                .color(ctx.c(ink)),
        )
        .child(detach);
    let mut out = col()
        .key(format!("prop-{key}-chip"))
        .w_full()
        .gap(space::S2);
    if !caption.is_empty() {
        out = out.child(
            ctx.label(caption, C::TextMuted)
                .key(format!("prop-{key}-caption")),
        );
    }
    out.child(chip)
}

fn field_name<'a>(caption: &'a str, key: &'a str) -> &'a str {
    if caption.is_empty() { key } else { caption }
}
