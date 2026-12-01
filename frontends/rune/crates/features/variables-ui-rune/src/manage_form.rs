//! A form that adds something to a collection, a mode or a variable: a field for the name, an Add button, and the line under them.
//!
//! The text and what it comes to are the app layer's (`ManageState::drafts`: the rule of the kind, the limits, the names it is compared
//! with). The text is sent as it is typed (`ManageOp::SetDraft`); the check comes back and this draws it: a refusal in the field once
//! something was typed, a warning or the rule of the name under it, and Add off while the name cannot be sent. Return in the field adds (read before the field sees it, as the web's form does, because the field would take it as "done"; Return on the Add button presses it); leaving the field adds nothing.

use crate::field::{Wire, text_field};
use crate::manage_words::{Tone, add_note};
use crate::ui::{Host, Out, PanelUi};
use meldframe_app_model::{Action, ManageLimits, ManageOp, NameDraft, VariableEntity};
use meldframe_ui_rune::bound::{self, Colour as C, Theme, colour, size, space};
use meldframe_ui_rune::controls::{Button, Kit, Size, Variant};
use rune::{El, Key, Mods, col, el, row, text};
use std::rc::Rc;

/// What a form is.
pub(crate) struct Form<'a> {
    pub entity: VariableEntity,
    /// Names the form in keys: `collection`, `mode` or `variable`.
    pub id: &'static str,
    pub label: &'static str,
    pub submit: &'static str,
    pub placeholder: &'static str,
    pub draft: &'a NameDraft,
    pub limits: &'a ManageLimits,
}

/// The draft key of a form's field in the view state.
pub(crate) fn draft_key(id: &str) -> String {
    format!("form-{id}")
}

/// The form: `extra`, with its width, stands between the field and the button (the type of a new variable, where the values of a new mode
/// come from), and the row wraps when they do not fit; `add` makes the action that adds, from the name the check made.
pub(crate) fn name_form<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    ui: &PanelUi,
    f: &Form<'_>,
    extra: Option<(El, f32)>,
    add: Rc<dyn Fn(String) -> Action>,
) -> El {
    let theme = if kit.dark { Theme::Dark } else { Theme::Light };
    let note = add_note(f.entity, f.draft, f.limits);
    let error = f.draft.check.error.is_some();
    let entity = f.entity;
    let set: Rc<dyn Fn(String) -> Action> = Rc::new(move |text| Action::Manage {
        op: ManageOp::SetDraft { form: entity, text },
    });
    let name = f.draft.check.name.clone();
    let send_add = {
        let (send, add, name) = (host.send.clone(), add, name);
        move |s: &mut S| {
            if !error {
                send(s, Out::Action(add(name.clone())));
            }
        }
    };
    let field = text_field(
        kit,
        host,
        ui,
        (&draft_key(f.id), format!("manage-new-{}", f.id)),
        f.label,
        f.draft.text.clone(),
        Wire {
            change: Some(set),
            commit: None,
            placeholder: f.placeholder,
            error: note
                .as_ref()
                .filter(|n| n.tone == Tone::Error)
                .map(|n| n.text.clone()),
        },
    )
    .grow(1.0)
    .min_w(size::CHAT / 2.0)
    .on_key_preview({
        let go = send_add.clone();
        move |s: &mut S, ev: &rune::KeyEvent, _: &mut rune::Tx| {
            let enter = ev.key == Key::Enter && ev.mods == Mods::default();
            if enter {
                go(s);
            }
            enter
        }
    });
    let button = {
        let go = send_add.clone();
        Button::new("add", f.submit)
            .variant(Variant::Primary)
            .size(Size::Small)
            .disabled(error)
            .on_press(go)
            .build(kit)
            .key(format!("manage-add-{}", f.id))
    };
    let mut line = row()
        .w_full()
        .gap(space::S2)
        .items_center()
        .flex_wrap()
        .child(field);
    if let Some((extra, width)) = extra {
        line = line.child(el().w(width).child(extra));
    }
    let mut out = col()
        .key(format!("manage-form-{}", f.id))
        .w_full()
        .gap(space::S1)
        .child(line.child(button));
    if let Some(n) = note.filter(|n| n.tone != Tone::Error) {
        let ink = match n.tone {
            Tone::Warning => C::TextStrong,
            _ => C::TextMuted,
        };
        out = out.child(
            text(n.text)
                .key(format!("manage-note-{}", f.id))
                .font(bound::text_style(
                    bound::font_size::CAPTION,
                    bound::font_weight::REGULAR,
                ))
                .color(colour(theme, ink))
                .wrap()
                .w_full(),
        );
    }
    out
}
