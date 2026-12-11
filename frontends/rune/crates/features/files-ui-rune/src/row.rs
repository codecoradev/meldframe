//! One file of the list: its title (or its id when it has none), its id and the time it last changed in small text, and the buttons Open,
//! Rename and Delete named for it, so a list of rows has a distinct name for each. A row whose title is being edited shows the field in
//! the title's place.
//!
//! Every text of a row came from the server and was made safe and capped where it entered the app layer (rule U9), so nothing here cleans
//! one; each element that shows one breaks it anywhere, so a long unbroken title stays in its box.

use crate::keys;
use crate::ui::{Out, Props, Send};
use meldframe_app::{FileRow, FilesOp};
use meldframe_ui_rune::bound::{self, Colour, Theme, colour, radius, space};
use meldframe_ui_rune::controls::{Button, Commit, Field, FieldSize, Kit, Size, Variant};
use meldframe_ui_rune::words::when;
use rune::{El, TextEdit, Tx, col, row, text};
use std::rc::Rc;

/// The title of a row as a person reads it: the file title, or the id of a file that has none.
pub(crate) fn name_of(r: &FileRow) -> &str {
    r.title.as_deref().unwrap_or(&r.id)
}

/// A small button of a row that sends `op`, named for the file.
#[allow(clippy::too_many_arguments)]
fn button<S: 'static>(
    k: &Kit,
    send: &Send<S>,
    key: String,
    words: &str,
    about: &str,
    variant: Variant,
    enabled: bool,
    op: FilesOp,
) -> El {
    let send = Rc::clone(send);
    Button::new("button", words)
        .size(Size::Small)
        .variant(variant)
        .disabled(!enabled)
        .on_press(move |s: &mut S| send(s, Out::Op(op.clone())))
        .build(k)
        .key(key)
        .label(format!("{words} {about}"))
}

/// The field that edits the title of row `id`: Return or leaving it sends the text as typed, Escape puts the title back and cancels.
fn title_field<S: 'static>(
    k: &Kit,
    send: &Send<S>,
    id: &str,
    shown: &str,
    edit: &TextEdit,
    access: fn(&mut S) -> &mut TextEdit,
) -> El {
    let (on_commit, on_cancel, id) = (Rc::clone(send), Rc::clone(send), id.to_owned());
    let (back, back_cancel) = (id.clone(), id.clone());
    Field::new(keys::TITLE_FIELD, "File title", shown, edit)
        .label_hidden()
        .placeholder("No title")
        .size(FieldSize::Dense)
        .on_edit(access)
        .on_commit_how(move |s: &mut S, tx: &mut Tx, how| {
            let title = Some(access(s).text.clone());
            on_commit(
                s,
                Out::Op(FilesOp::Rename {
                    id: id.clone(),
                    title,
                }),
            );
            // The field is replaced by the text when the edit ends and the focus would be nowhere: it goes to the Rename button of
            // this row (keyed by the file, not by its place), once that is on screen. Leaving the field is the person's own move.
            if how == Commit::Return {
                tx.focus_when_shown(keys::row("rename", &back), true);
            }
        })
        .on_cancel(move |s: &mut S, tx: &mut Tx| {
            on_cancel(s, Out::Op(FilesOp::CancelRename {}));
            tx.focus_when_shown(keys::row("rename", &back_cancel), true);
        })
        .build(k)
}

/// The small text under the title: the id (for a file that has a title), whether the editor has it open, and when it last changed.
fn meta(r: &FileRow, zone: i32) -> String {
    let mut parts = Vec::new();
    if r.title.is_some() {
        parts.push(r.id.clone());
    }
    if r.current {
        parts.push("Open now".to_owned());
    }
    parts.push(format!("Updated {}", when(r.updated_at_ms, zone)));
    parts.join(" \u{b7} ")
}

/// One row of the list.
pub(crate) fn file_row<S: 'static>(
    props: Props<'_>,
    k: &Kit,
    send: &Send<S>,
    r: &FileRow,
    access: fn(&mut S) -> &mut TextEdit,
) -> El {
    let theme: Theme = props.theme;
    let name = words_name(r);
    let editing = props.files.renaming.as_deref() == Some(r.id.as_str());
    let title = if editing {
        title_field(
            k,
            send,
            &r.id,
            r.title.as_deref().unwrap_or(""),
            &props.ui.edit,
            access,
        )
    } else {
        text(name.clone())
            .key(keys::row("name", &r.id))
            .font(bound::label_strong())
            .color(colour(theme, Colour::TextStrong))
            .wrap_anywhere()
    };
    let free = !r.busy;
    let buttons = row()
        .key(keys::row("buttons", &r.id))
        .gap(space::S2)
        .flex_wrap()
        .justify_end()
        .child(button(
            k,
            send,
            keys::row("open", &r.id),
            "Open",
            &name,
            Variant::Primary,
            free,
            FilesOp::Open { id: r.id.clone() },
        ))
        .child(button(
            k,
            send,
            keys::row("rename", &r.id),
            "Rename",
            &name,
            Variant::Secondary,
            free && !editing,
            FilesOp::StartRename { id: r.id.clone() },
        ))
        .child(button(
            k,
            send,
            keys::row("delete", &r.id),
            "Delete",
            &name,
            Variant::Secondary,
            free,
            FilesOp::AskDelete { id: r.id.clone() },
        ));
    row()
        .key(keys::row("row", &r.id))
        .role("group")
        .label(name)
        .w_full()
        .gap(space::S3)
        .px(space::S3)
        .py(space::S3)
        .center_y()
        .radius(radius::MD)
        .border(1.0, colour(theme, Colour::Hairline))
        .fill(colour(theme, Colour::Field))
        .child(
            col()
                .gap(space::S1)
                .grow(1.0)
                .min_w(0.0)
                .child(title)
                .child(
                    text(meta(r, props.utc_offset_min))
                        .key(keys::row("meta", &r.id))
                        .font(bound::caption())
                        .color(colour(theme, Colour::TextMuted))
                        .wrap_anywhere(),
                ),
        )
        .child(buttons)
}

/// The name a button and the row are labelled with.
fn words_name(r: &FileRow) -> String {
    meldframe_ui_rune::words::name_of(name_of(r)).to_owned()
}
