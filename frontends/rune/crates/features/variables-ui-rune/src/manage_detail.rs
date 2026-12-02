//! The collection the manage view shows: its name and summary, its modes (the first is the default one), the form that adds a mode, the
//! form that adds a variable, and the variables as a table with their type and how many times each is used.

use crate::keys;
use crate::manage_form::{Form, name_form};
use crate::manage_rename::{is_editing, remove_button, rename_button, rename_field};
use crate::manage_words::summary;
use crate::ui::{Host, PanelUi};
use meldframe_app_model::{
    Action, CollectionRow, ManageState, ManageTarget, VariableEntity, VariablesPanel,
};
use meldframe_protocol::VarType;
use meldframe_ui_rune::bound::{self, Colour as C, Theme, colour, size, space};
use meldframe_ui_rune::controls::{Kit, Segment, Segmented};
use meldframe_ui_rune::words::name_of;
use rune::{El, col, row, text};
use std::rc::Rc;

fn heading(theme: Theme, key: &'static str, words: &'static str) -> El {
    text(words)
        .key(key)
        .role("heading")
        .font(bound::text_style(
            bound::font_size::BODY,
            bound::font_weight::SEMIBOLD,
        ))
        .color(colour(theme, C::TextStrong))
}

fn small(theme: Theme, words: String, key: String, ink: C) -> El {
    text(words)
        .key(key)
        .font(bound::text_style(
            bound::font_size::SMALL,
            bound::font_weight::REGULAR,
        ))
        .color(colour(theme, ink))
}

/// The modes: a chip for each with the word `default` on the first, and the form that adds one with the choice of the mode it copies.
fn modes<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    ui: &PanelUi,
    theme: Theme,
    c: &CollectionRow,
    m: &ManageState,
) -> El {
    let mut chips = row().w_full().gap(space::S2).flex_wrap();
    for (i, mode) in c.modes.iter().enumerate() {
        let target = ManageTarget::Mode {
            collection: c.id.clone(),
            id: mode.id.clone(),
        };
        let subject = format!("mode {}", name_of(&mode.name));
        let key = keys::mode("manage-mode", &c.id, &mode.id);
        if is_editing(m.rename.as_ref(), &target) {
            if let Some(f) = &m.rename {
                chips = chips.child(
                    col()
                        .key(key)
                        .w_full()
                        .padding(space::S2)
                        .radius(bound::radius::MD)
                        .fill(colour(theme, C::Field))
                        .child(rename_field(kit, host, ui, f, &m.limits, &subject)),
                );
            }
            continue;
        }
        let mut chip = row()
            .key(key)
            .role("group")
            .label(name_of(&mode.name))
            .gap(space::S2)
            .pl(space::S3)
            .pr(space::S1)
            .py(space::S1)
            .radius(bound::radius::MD)
            .fill(colour(theme, C::Field))
            .items_center()
            .child(
                small(
                    theme,
                    name_of(&mode.name).to_owned(),
                    "name".into(),
                    C::Text,
                )
                .truncate(),
            );
        if i == 0 {
            chip = chip.child(small(
                theme,
                "default".into(),
                "default".into(),
                C::TextMuted,
            ));
        }
        chip = chip.child(rename_button(kit, host, &target, &subject));
        if i > 0 {
            chip = chip.child(remove_button(kit, host, &target, "Remove", &subject));
        }
        chips = chips.child(chip);
    }
    // The mode the next one copies: the default (first) unless another was picked and is still there.
    let from = ui
        .copy_from(&c.id)
        .filter(|f| c.modes.iter().any(|m| m.id == *f))
        .or_else(|| c.modes.first().map(|m| m.id.clone()))
        .unwrap_or_default();
    let options = c
        .modes
        .iter()
        .map(|m| Segment::new(m.id.clone(), name_of(&m.name)))
        .collect();
    let (access, collection) = (host.ui.clone(), c.id.clone());
    let pick = Segmented::new(
        "copy-from",
        "Copy the values of the new mode from",
        options,
        Some(&from),
    )
    // A collection holds up to 16 modes, with names of up to 256 characters.
    .wrapping()
    .on_select({
        let collection = collection.clone();
        move |s: &mut S, mode: &str| access(s).set_copy_from(&collection, mode)
    })
    .build(kit)
    .key(keys::collection("manage-copy-from", &c.id));
    let add: Rc<dyn Fn(String) -> Action> = Rc::new(move |name| Action::AddMode {
        collection: collection.clone(),
        name,
        copy_from: Some(from.clone()).filter(|f| !f.is_empty()),
    });
    let form = Form {
        entity: VariableEntity::Mode,
        id: "mode",
        label: "New mode name",
        submit: "Add mode",
        placeholder: "dark",
        draft: &m.drafts.mode,
        limits: &m.limits,
    };
    col()
        .key(keys::collection("manage-modes", &c.id))
        .role("group")
        .label(format!("Modes of {}", name_of(&c.name)))
        .w_full()
        .gap(space::S2)
        .child(heading(theme, "modes-title", "Modes"))
        .child(chips)
        .child(name_form(
            kit,
            host,
            ui,
            &form,
            Some((pick, size::SIDEBAR)),
            add,
        ))
}

/// The variables: the form that adds one with the choice of its type, and the table.
fn variables<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    ui: &PanelUi,
    theme: Theme,
    c: &CollectionRow,
    m: &ManageState,
) -> El {
    let kind = ui.new_kind();
    let access = host.ui.clone();
    let options = [VarType::Color, VarType::Number]
        .map(|k| Segment::new(type_id(k), crate::words::type_label(k)))
        .to_vec();
    let pick = Segmented::new(
        "new-type",
        "Type of the new variable",
        options,
        Some(type_id(kind)),
    )
    .on_select(move |s: &mut S, id: &str| {
        access(s).set_new_kind(if id == "number" {
            VarType::Number
        } else {
            VarType::Color
        })
    })
    .build(kit)
    .key("manage-new-type")
    .w(bound::size::CONTROL_XL * 4.0);
    let collection = c.id.clone();
    let add: Rc<dyn Fn(String) -> Action> = Rc::new(move |name| Action::AddVariable {
        collection: collection.clone(),
        name,
        kind,
    });
    let form = Form {
        entity: VariableEntity::Variable,
        id: "variable",
        label: "New variable name",
        submit: "Add variable",
        placeholder: "color/brand-500",
        draft: &m.drafts.variable,
        limits: &m.limits,
    };
    let mut out = col()
        .key(keys::collection("manage-variables", &c.id))
        .role("group")
        .label(format!("Variables of {}", name_of(&c.name)))
        .w_full()
        .gap(space::S2)
        .child(heading(theme, "variables-title", "Variables"))
        .child(name_form(
            kit,
            host,
            ui,
            &form,
            Some((pick, size::CONTROL_XL * 4.0)),
            add,
        ));
    if c.variables.is_empty() {
        let words = if c.matched == 0 {
            "This collection has no variables yet. Add one above."
        } else {
            "No variable of this collection is listed."
        };
        return out.child(small(
            theme,
            words.to_owned(),
            "manage-no-variables".into(),
            C::TextMuted,
        ));
    }
    let mut table = col()
        .key("manage-vars")
        .role("table")
        .label(format!("Variables of {}", name_of(&c.name)))
        .w_full();
    for v in &c.variables {
        let target = ManageTarget::Variable { id: v.id.clone() };
        let subject = name_of(&v.name).to_owned();
        let name_cell = match m.rename.as_ref().filter(|f| f.target == target) {
            Some(f) => rename_field(kit, host, ui, f, &m.limits, &subject)
                .grow(1.0)
                .min_w(0.0),
            None => small(
                theme,
                subject.clone(),
                keys::variable("manage-var-name", &v.id),
                C::Text,
            )
            .truncate()
            .grow(1.0)
            .min_w(0.0),
        };
        let mut line = row()
            .key(keys::variable("manage-var", &v.id))
            .role("row")
            .w_full()
            .gap(space::S2)
            .py(space::S1)
            .items_center()
            .child(name_cell)
            .child(small(
                theme,
                crate::words::type_label(v.kind).to_owned(),
                keys::variable("manage-var-type", &v.id),
                C::TextSecondary,
            ))
            .child(small(
                theme,
                v.used_by.to_string(),
                keys::variable("manage-var-uses", &v.id),
                if v.used_by == 0 {
                    C::TextMuted
                } else {
                    C::Text
                },
            ));
        if !is_editing(m.rename.as_ref(), &target) {
            line = line.child(rename_button(kit, host, &target, &subject));
        }
        table = table.child(line.child(remove_button(kit, host, &target, "Remove", &subject)));
    }
    out = out.child(table);
    if c.matched > c.variables.len() {
        out = out.child(small(
            theme,
            format!("Showing {} of {} variables.", c.variables.len(), c.matched),
            "manage-cut".into(),
            C::TextMuted,
        ));
    }
    out
}

fn type_id(k: VarType) -> &'static str {
    match k {
        VarType::Color => "color",
        VarType::Number => "number",
    }
}

/// The title of a collection (or the field that renames it), its summary, and its Rename and Remove buttons.
fn header<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    ui: &PanelUi,
    theme: Theme,
    c: &CollectionRow,
    panel: &VariablesPanel,
    m: &ManageState,
) -> El {
    let target = ManageTarget::Collection { id: c.id.clone() };
    let subject = format!("collection {}", name_of(&c.name));
    let editing = is_editing(m.rename.as_ref(), &target);
    let title = match m.rename.as_ref().filter(|_| editing) {
        Some(f) => rename_field(kit, host, ui, f, &m.limits, &subject),
        None => text(name_of(&c.name))
            .key("manage-title")
            .role("heading")
            .font(bound::text_style(
                bound::font_size::TITLE,
                bound::font_weight::SEMIBOLD,
            ))
            .color(colour(theme, C::TextStrong))
            .truncate(),
    };
    let mut buttons = row().gap(space::S2);
    if !editing {
        buttons = buttons.child(rename_button(kit, host, &target, &subject));
    }
    buttons = buttons.child(remove_button(
        kit,
        host,
        &target,
        "Remove collection",
        &subject,
    ));
    row()
        .w_full()
        .gap(space::S3)
        .items_start()
        .child(
            col()
                .gap(space::S1)
                .grow(1.0)
                .min_w(0.0)
                .child(title)
                .child(small(
                    theme,
                    summary(c, panel),
                    "manage-summary".into(),
                    C::TextMuted,
                )),
        )
        .child(buttons)
}

/// The detail of `c`: the title and summary, the modes and the variables.
pub(crate) fn detail<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    ui: &PanelUi,
    c: &CollectionRow,
    panel: &VariablesPanel,
    m: &ManageState,
) -> El {
    let theme = if kit.dark { Theme::Dark } else { Theme::Light };
    col()
        .key(keys::collection("manage-detail", &c.id))
        .w_full()
        .gap(space::S4)
        .padding(space::S4)
        .child(header(kit, host, ui, theme, c, panel, m))
        .child(modes(kit, host, ui, theme, c, m))
        .child(variables(kit, host, ui, theme, c, m))
}
