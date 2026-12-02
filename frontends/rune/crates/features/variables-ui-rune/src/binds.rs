//! The buttons that bind a variable to a field of the one selected node, under its row.

use crate::keys;
use crate::ui::{Host, Out};
use crate::words::field_label;
use meldframe_app::variables::variables_panel::field_name;
use meldframe_app_model::{Action, BindOption, VariableRow};
use meldframe_ui_rune::bound::space;
use meldframe_ui_rune::controls::{Button, Kit, Size};
use rune::{El, row};

/// The toggle of one field a variable fits: pressed while the field of the selected node is bound to the variable; a press binds it, or
/// lets it go when it is bound already.
fn button<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    target: &str,
    v: &VariableRow,
    b: &BindOption,
) -> El {
    let (send, id, variable, bound_now, field) = (
        host.send.clone(),
        target.to_owned(),
        v.id.clone(),
        b.bound,
        b.field,
    );
    Button::new("bind", field_label(field))
        .size(Size::Small)
        .toggle(b.bound)
        .on_press(move |s: &mut S| {
            send(
                s,
                Out::Action(Action::BindProperty {
                    id: id.clone(),
                    field,
                    variable: (!bound_now).then(|| variable.clone()),
                }),
            );
        })
        .build(kit)
        .key(format!("var-bind@{}@{}", v.id, field_name(field)))
}

/// The group of toggles of `v`, one for each field it fits, or none when no node is selected (the app layer lists none for none or for
/// several) or the node takes none of them.
pub(crate) fn group<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    target: Option<&str>,
    v: &VariableRow,
) -> Option<El> {
    let (target, false) = (target?, v.binds.is_empty()) else {
        return None;
    };
    let mut binds = row()
        .key(keys::variable("var-binds", &v.id))
        .role("group")
        .label(format!(
            "Bind {} to the selection",
            meldframe_ui_rune::words::name_of(&v.name)
        ))
        .gap(space::S1);
    for b in &v.binds {
        binds = binds.child(button(kit, host, target, v, b));
    }
    Some(binds)
}
