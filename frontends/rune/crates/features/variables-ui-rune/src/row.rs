//! A variable of the list: its swatch for a colour, its name, the value it has in the mode its collection is on as a field, and the buttons
//! that bind it to a field of the selected node.

use crate::field::{Wire, text_field};
use crate::keys;
use crate::ui::{Host, PanelUi};
use crate::words::{display, mode_name, shown_value, use_words};
use meldframe_app_model::{Action, CollectionRow, TypedText, VariableRow};
use meldframe_ui_rune::bound::{self, Colour as C, Theme, colour, space};
use meldframe_ui_rune::controls::{Kit, drawable, swatch};
use meldframe_ui_rune::words::name_of;
use rune::{El, col, row, text};
use std::rc::Rc;

/// The row of `v`, a variable of collection `c`. `target` is the one selected node, which the bind buttons act on.
pub(crate) fn variable_row<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    ui: &PanelUi,
    c: &CollectionRow,
    v: &VariableRow,
    target: Option<&str>,
) -> El {
    let theme = if kit.dark { Theme::Dark } else { Theme::Light };
    let ink = |role| colour(theme, role);
    let name = name_of(&v.name).to_owned();
    let bound_now = v.binds.iter().any(|b| b.bound);
    let val = shown_value(c, &v.values);
    let (name_ink, weight) = if bound_now {
        (C::ChipText, bound::font_weight::MEDIUM)
    } else {
        (C::TextSecondary, bound::font_weight::REGULAR)
    };
    let mut head = row()
        .key(keys::variable("var-head", &v.id))
        .w_full()
        .gap(space::S2)
        .items_center();
    // The colour the value comes to in this mode, for a colour whose text is one the swatch can draw.
    let mut label = row().gap(space::S2).items_center().grow(1.0).min_w(0.0);
    if let Some(val) = val
        && drawable(&val.resolved).is_some()
    {
        label = label.child(swatch(&val.resolved, ink(C::Border)));
    }
    label = label.child(
        text(name.clone())
            .key(keys::variable("var-name", &v.id))
            .font(bound::text_style(bound::font_size::SMALL, weight))
            .color(ink(name_ink))
            .truncate()
            .grow(1.0)
            .min_w(0.0),
    );
    head = head.child(label);
    if let Some(val) = val {
        let (variable, mode) = (v.id.clone(), val.mode.clone());
        let commit: Rc<dyn Fn(String) -> Action> = Rc::new(move |text| Action::Typed {
            entry: TypedText::VariableValue {
                variable: variable.clone(),
                mode: mode.clone(),
                text,
            },
        });
        let key = keys::value(&v.id, &val.mode);
        head = head.child(
            text_field(
                kit,
                host,
                ui,
                (&key, key.clone()),
                &format!("{name} in {}", mode_name(c, &val.mode)),
                display(val),
                Wire {
                    change: None,
                    commit: Some(commit),
                    placeholder: "",
                    error: None,
                },
            )
            .grow(1.0)
            .min_w(0.0),
        );
    }
    let mut out = col()
        .key(keys::variable("var", &v.id))
        .role("group")
        .label(name.clone())
        .description(use_words(v.used_by))
        .w_full()
        .gap(space::S1)
        .child(head);
    if let Some(binds) = crate::binds::group(kit, host, target, v) {
        out = out.child(binds);
    }
    out
}
