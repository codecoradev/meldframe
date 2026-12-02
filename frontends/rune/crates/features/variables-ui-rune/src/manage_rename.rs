//! The Rename and Remove buttons of the manage view and the field that takes the place of a name while it is renamed.
//!
//! The field is app state (`ManageState::rename`): its text, what the name comes to (the rules of an addition without the own name among the
//! names taken; a text that is the name it has now or the one the field opened with is no change, so an untouched field never undoes another
//! actor's rename), and what changed under it. The text is sent as it is typed (`ManageOp::SetRenameText`); Return saves and Escape cancels,
//! read before the field sees them; the app layer closes the field once the change was made and keeps it, with its text, while the change
//! is refused. Whoever closes it, the focus goes back to the Rename button that opened it.

use crate::field::{Wire, text_field};
use crate::keys;
use crate::manage_rename_words::{moved_words, rename_note};
use crate::manage_words::Tone;
use crate::ui::{Host, Out, PanelUi};
use meldframe_app_model::{Action, ManageLimits, ManageOp, ManageTarget, RenameField};
use meldframe_ui_rune::bound::{self, Colour as C, Theme, colour, size, space};
use meldframe_ui_rune::controls::{Button, Kit, Size, Variant};
use rune::{El, Key, Mods, Tx, col, row, text};
use std::rc::Rc;

/// Whether the field of a rename is open for `t`.
pub(crate) fn is_editing(f: Option<&RenameField>, t: &ManageTarget) -> bool {
    f.is_some_and(|f| f.target == *t)
}

/// The key of the Rename button of a target, where the focus goes back to.
pub(crate) fn rename_key(t: &ManageTarget) -> String {
    format!("manage-rename@{}", keys::target(t))
}

/// The key of the Remove button of a target.
pub(crate) fn remove_key(t: &ManageTarget) -> String {
    format!("manage-remove@{}", keys::target(t))
}

fn ask<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    key: String,
    shown: &'static str,
    name: String,
    (op, focus): (ManageOp, &'static str),
) -> El {
    let send = host.send.clone();
    Button::new("ask", shown)
        .size(Size::Small)
        .on_press_tx(move |s: &mut S, tx: &mut Tx| {
            send(s, Out::Action(Action::Manage { op: op.clone() }));
            tx.focus_when_shown(focus, true);
        })
        .build(kit)
        .label(name)
        .key(key)
}

/// The Rename button of a collection, a mode or a variable: its name says which (`Rename variable bg`).
pub(crate) fn rename_button<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    t: &ManageTarget,
    subject: &str,
) -> El {
    ask(
        kit,
        host,
        rename_key(t),
        "Rename",
        format!("Rename {subject}"),
        (
            ManageOp::StartRename { target: t.clone() },
            "manage-renaming",
        ),
    )
}

/// The Remove button: `shown` is its word (`Remove`, `Remove collection`).
pub(crate) fn remove_button<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    t: &ManageTarget,
    shown: &'static str,
    subject: &str,
) -> El {
    ask(
        kit,
        host,
        remove_key(t),
        shown,
        format!("Remove {subject}"),
        (ManageOp::AskRemove { target: t.clone() }, "remove-cancel"),
    )
}

/// The field of a rename of `subject` (`collection theme`, `mode dark`, `color/bg`), with Save, Cancel and the line under them.
pub(crate) fn rename_field<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    ui: &PanelUi,
    f: &RenameField,
    limits: &ManageLimits,
    subject: &str,
) -> El {
    let theme = if kit.dark { Theme::Dark } else { Theme::Light };
    let note = rename_note(f.target.entity(), f, limits);
    let blocked = f.check.error.is_some();
    let back = rename_key(&f.target);
    let set: Rc<dyn Fn(String) -> Action> = Rc::new(|text| Action::Manage {
        op: ManageOp::SetRenameText { text },
    });
    let act = {
        let (send, back) = (host.send.clone(), back.clone());
        move |s: &mut S, tx: &mut Tx, op: ManageOp| {
            send(s, Out::Action(Action::Manage { op }));
            tx.focus_when_shown(back.clone(), true);
        }
    };
    let field = text_field(
        kit,
        host,
        ui,
        ("rename", "manage-renaming".to_owned()),
        &format!("New name of {subject}"),
        f.text.clone(),
        Wire {
            change: Some(set),
            commit: None,
            placeholder: "",
            error: (note.tone == Tone::Error).then(|| note.text.clone()),
        },
    )
    .grow(1.0)
    .min_w(size::CHAT / 2.0)
    .on_key_preview({
        let act = act.clone();
        move |s: &mut S, ev: &rune::KeyEvent, tx: &mut Tx| {
            if ev.mods != Mods::default() {
                return false;
            }
            match ev.key {
                Key::Enter if !blocked => act(s, tx, ManageOp::SubmitRename {}),
                Key::Escape => act(s, tx, ManageOp::CancelRename {}),
                _ => return false,
            }
            true
        }
    });
    let save = {
        let act = act.clone();
        Button::new("save", "Save")
            .variant(Variant::Primary)
            .size(Size::Small)
            .disabled(blocked)
            .on_press_tx(move |s: &mut S, tx: &mut Tx| act(s, tx, ManageOp::SubmitRename {}))
            .build(kit)
            .label(format!("Save the new name of {subject}"))
            .key("manage-rename-save")
    };
    let cancel = Button::new("cancel", "Cancel")
        .size(Size::Small)
        .on_press_tx(move |s: &mut S, tx: &mut Tx| act(s, tx, ManageOp::CancelRename {}))
        .build(kit)
        .label(format!("Cancel renaming {subject}"))
        .key("manage-rename-cancel");
    let small = bound::text_style(bound::font_size::CAPTION, bound::font_weight::REGULAR);
    let ink = match note.tone {
        Tone::Warning => C::TextStrong,
        _ => C::TextMuted,
    };
    let mut out = col()
        .key("manage-rename-form")
        .w_full()
        .gap(space::S1)
        .child(
            row()
                .w_full()
                .gap(space::S2)
                .items_center()
                .flex_wrap()
                .child(field)
                .child(save)
                .child(cancel),
        );
    if note.tone != Tone::Error {
        out = out.child(
            text(note.text)
                .key("manage-rename-note")
                .font(small)
                .color(colour(theme, ink))
                .wrap()
                .w_full(),
        );
    }
    // Always on the page, so that the words are announced when they are put in.
    out.child(
        text(moved_words(&f.opened, &f.current).unwrap_or_default())
            .key("manage-rename-moved")
            .role("status")
            .font(small)
            .color(colour(theme, C::TextStrong))
            .wrap()
            .w_full(),
    )
}
