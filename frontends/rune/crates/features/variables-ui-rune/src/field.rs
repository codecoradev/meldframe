//! The one way a text field of the panel is made: its text is the host's edit, a change or a commit becomes an action, and Escape puts the
//! app layer's text back.

use crate::ui::{Access, Host, PanelUi, Send};
use meldframe_app_model::Action;
use meldframe_ui_rune::controls::{Field, FieldSize, Kit};
use meldframe_ui_rune::drafts::HasDrafts;
use rune::{El, TextEdit, Tx};
use std::rc::Rc;

/// What a field of the panel does with its text.
pub(crate) struct Wire {
    /// The action a change of the text sends as it is typed, if the app layer follows it (the search, a name with a check).
    pub change: Option<Rc<dyn Fn(String) -> Action>>,
    /// The action a commit (Return, or leaving the field) sends.
    pub commit: Option<Rc<dyn Fn(String) -> Action>>,
    /// Shown while the field is empty.
    pub placeholder: &'static str,
    /// The words of a refusal of the text: the field is drawn in the danger colours and says them under it.
    pub error: Option<String>,
}

/// A text field named `label` with no label on the screen, in a dense row. `draft` is its key in the view state, `key` its key in the
/// tree and `value` the text the app layer shows (it replaces the edit when it changes).
pub(crate) fn text_field<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    ui: &PanelUi,
    (draft, key): (&str, String),
    label: &str,
    value: String,
    wire: Wire,
) -> El {
    let fallback;
    let edit = match ui.edit(draft) {
        Some(e) => e,
        None => {
            fallback = TextEdit::new(value.as_str());
            &fallback
        }
    };
    let (access, send): (Access<S>, Send<S>) = (host.ui.clone(), host.send.clone());
    let draft = draft.to_owned();
    let mut field = Field::new("field", label, value, edit)
        .size(FieldSize::Dense)
        .label_hidden()
        .placeholder(wire.placeholder)
        .error(wire.error.unwrap_or_default())
        // Escape puts the text of the app layer back (the field does it before it reports); there is nothing more to do.
        .on_edit({
            let (access, draft) = (access.clone(), draft.clone());
            move |s: &mut S| access(s).edit_mut(&draft)
        });
    if let Some(change) = wire.change {
        let (access, send, draft) = (access.clone(), send.clone(), draft.clone());
        field = field.on_change(move |s: &mut S, _: &mut Tx| {
            let typed = access(s).typed(&draft);
            send(s, crate::ui::Out::Action(change(typed)));
        });
    }
    if let Some(commit) = wire.commit {
        let (access, send, draft) = (access.clone(), send.clone(), draft.clone());
        field = field.on_commit(move |s: &mut S, _: &mut Tx| {
            let typed = access(s).typed(&draft);
            send(s, crate::ui::Out::Action(commit(typed)));
            access(s).revert(&draft);
        });
    }
    field
        .on_cancel(|_: &mut S, _: &mut Tx| {})
        .build(kit)
        .key(key)
}
