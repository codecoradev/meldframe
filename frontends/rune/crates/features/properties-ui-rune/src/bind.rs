//! The bind button of a field and its picker, which lists the variables that fit the field and binds the one that is pressed.
//!
//! Whether the picker is open is the app layer's (`AppState::picker`, `Event::PickerChanged`): the popover is open while the picker is
//! the one of this field of this node, so opening or closing it from anywhere (another actor's change of the selection, Escape, a press
//! outside) is the app state changing, and this view only follows it. The rows and the notes are the app layer's: a name arrives made
//! safe to show, and the search text it keeps is trimmed and cut.

use crate::ctx::{Ctx, Opts};
use crate::swatch::swatch;
use meldframe_app::variables::variables_panel::{
    field_label as label, field_name, type_id as kind,
};
use meldframe_app_model::{Action, BindField, Picker, PickerRow};
use meldframe_protocol::VarType;
use meldframe_ui_rune::bound::{
    Colour as C, font_size, font_weight, radius, size, space, text_style,
};
use meldframe_ui_rune::controls::{Button, Popover, Size, Variant};
use rune::{El, ScrollSpec, Tx, col, row, text};

/// The bind button of `field` with its picker. The picker is mounted in the layer above the page while the app state says it is open.
pub(crate) fn bind<S: 'static>(ctx: &Ctx<S>, field: BindField) -> El {
    let key = field_name(field);
    let (send, id) = (ctx.sender(), ctx.p.id.clone());
    let mine = ctx.picker.filter(|p| p.id == id && p.field == field);
    // A press while it is open is a press outside as far as the popover is concerned, and it closes it (`on_close`): the press that
    // reaches this handler is the one that opens it.
    let press = {
        let (send, id) = (send.clone(), id.clone());
        move |s: &mut S, tx: &mut Tx| {
            if let Some(send) = &send {
                send(
                    s,
                    Action::OpenPicker {
                        id: id.clone(),
                        field,
                    },
                );
            }
            // The surface is mounted after the page, so the keyboard reaches it only at the end of the Tab order: opening it brings
            // the focus to its search, as the web's popover does.
            tx.focus_when_shown("prop-picker-query", true);
        }
    };
    let trigger = Button::new("bind", "Bind")
        .variant(Variant::Ghost)
        .size(Size::Small)
        .on_press_tx(press)
        .build(ctx.kit)
        .label(format!("Bind {} to a variable", label(field)))
        .key(format!("prop-{key}-bind"));
    let close = move |s: &mut S| {
        if let Some(send) = &send {
            send(s, Action::ClosePicker {});
        }
    };
    // One key for each field: the surface is anchored to its trigger and gives the focus back to it by that key, and three popovers with
    // one key were anchored to, and returned the focus to, whichever of the three buttons the page kept.
    // Placed as the web copy's: under the button, its end edge on the button's, 8 points away.
    let mut popover = Popover::new(format!("bind-popover-{key}"), trigger)
        .end_aligned()
        .gutter(space::S2)
        // The web's popover keeps Tab inside it (its content traps the focus).
        .trapped()
        .title(format!("Bind {}", label(field)))
        .open(mine.is_some())
        .on_close(close);
    if let Some(picker) = mine {
        popover = popover.child(body(ctx, picker));
    }
    let mut layer = Vec::new();
    let built = popover.build(ctx.kit, &mut layer);
    ctx.overlays(layer);
    built
}

/// The search, the rows and the notes of an open picker.
fn body<S: 'static>(ctx: &Ctx<S>, picker: &Picker) -> El {
    let search = ctx.text_field(
        "picker-query",
        "Search variables",
        picker.query.clone(),
        Opts::default(),
        // Escape in the search closes the picker, as it does from anywhere else in it.
        Some(Action::ClosePicker {}),
        |query| Action::SetPickerQuery { query },
    );
    let mut list = col()
        .key("picker-rows")
        .role("list")
        .label(format!("Variables for {}", label(picker.field)))
        .w_full()
        .max_h(size::CONTROL_LG * 6.0)
        .scroll(ScrollSpec::default());
    for r in &picker.rows {
        list = list.child(variable_row(ctx, picker, r));
    }
    let note = |words: String, key: &'static str| ctx.label(words, C::TextMuted).key(key);
    let mut out = col()
        .key("picker")
        .w_full()
        .gap(space::S2)
        .child(search)
        .child(list);
    if picker.rows.is_empty() {
        out = out.child(note(
            if picker.total == 0 {
                format!("This file has no {} variables.", kind(picker.kind))
            } else {
                "No variable matches the search.".to_owned()
            },
            "picker-empty",
        ));
    }
    out.child(note(
        format!(
            "Only {} variables are shown for {}.",
            kind(picker.kind),
            label(picker.field)
        ),
        "picker-note",
    ))
}

/// A variable: its swatch (for a colour), its name, and what it comes to. A press binds the field to it, and the app layer closes the
/// picker (it stays open when the bind is refused); the row of the variable the field is bound to is pressed.
fn variable_row<S: 'static>(ctx: &Ctx<S>, picker: &Picker, r: &PickerRow) -> El {
    let (send, id, field, variable) = (ctx.sender(), picker.id.clone(), picker.field, r.id.clone());
    let ink = if r.bound { C::ChipText } else { C::Text };
    let font = |w| text_style(font_size::SMALL, w);
    let mut e = row()
        .key(format!("picker-row-{}", r.id))
        .role("button")
        .label(r.name.clone())
        .description(r.collection.clone())
        .checked(r.bound)
        .focusable(true)
        .w_full()
        .h(size::CONTROL_LG)
        .px(space::S2)
        .gap(space::S2)
        .items_center()
        .radius(radius::SM)
        .press_on_return()
        .on_press(move |s: &mut S| {
            if let Some(send) = &send {
                send(
                    s,
                    Action::BindProperty {
                        id: id.clone(),
                        field,
                        variable: Some(variable.clone()),
                    },
                );
            }
        });
    if r.bound {
        e = e.fill(ctx.c(C::ChipBg));
    }
    if r.kind == VarType::Color {
        e = e.child(swatch(&r.resolved, ctx.c(C::Border)));
    }
    e.child(
        text(r.name.clone())
            .key("name")
            .font(font(font_weight::REGULAR))
            .color(ctx.c(ink))
            .truncate()
            .grow(1.0)
            .min_w(0.0)
            .a11y_hidden(),
    )
    .child(
        text(r.resolved.clone())
            .key("value")
            .font(font(font_weight::REGULAR))
            .color(ctx.c(C::TextMuted))
            .a11y_hidden(),
    )
}
