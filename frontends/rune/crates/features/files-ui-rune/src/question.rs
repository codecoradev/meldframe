//! The question the app layer holds before a delete (`FilesState::asking`), drawn as the kit's Dialog.
//!
//! It is a modal surface over a scrim that names the file and says that a delete is final and cannot be undone, with two buttons, Delete
//! and Cancel, and the focus on Cancel, the safe one, when it opens. The focus rules are the kit's: Tab cycles over the dialog's
//! controls and the page under it takes neither focus nor press, Escape and a press on the scrim ask for the close (`FilesOp::CancelDelete`),
//! and the focus goes back to the control that had it when the dialog opened (Delete of the row); after a confirmed delete, whose row is gone, it
//! goes to Create file, which stays.
//!
//! The question and whether it is still open are the app layer's: this draws what it says and sends the answers.

use crate::ui::{Out, Props, Send};
use crate::{keys, row::name_of};
use meldframe_app::FilesOp;
use meldframe_ui_rune::bound::space;
use meldframe_ui_rune::controls::{Button, Dialog, Kit, Size, Variant};
use meldframe_ui_rune::words::name_of as safe;
use rune::{El, Tx, col, row};
use std::rc::Rc;

fn answer<S: 'static>(
    k: &Kit,
    send: &Send<S>,
    key: &'static str,
    label: &str,
    variant: Variant,
    op: FilesOp,
) -> El {
    let send = Rc::clone(send);
    Button::new("button", label)
        .size(Size::Small)
        .variant(variant)
        .on_press_tx(move |s: &mut S, tx: &mut Tx| {
            let confirmed = matches!(op, FilesOp::ConfirmDelete {});
            send(s, Out::Op(op.clone()));
            // The row, and so the Delete button the dialog would give the focus back to, goes when the answer comes: the focus goes to
            // the control that stays, once it is on screen. Cancel keeps the kit's own hand-back to the Delete of its row.
            if confirmed {
                tx.focus_when_shown(keys::CREATE, true);
            }
        })
        .build(k)
        .key(key)
}

/// The dialog of the question, put in `layer` while one is asked.
pub fn delete_dialog<S: 'static>(
    props: Props<'_>,
    send: impl Fn(&mut S, Out) + 'static,
    layer: &mut Vec<El>,
) {
    let Some(q) = &props.files.asking else { return };
    let send: Send<S> = Rc::new(send);
    let k = meldframe_ui_rune::bound::shared_kit(props.theme);
    // The file the question names: its title now (a rename since the question was asked shows), else the one the question holds.
    let shown = props.files.rows.iter().find(|r| r.id == q.id).map_or_else(
        || safe(q.title.as_deref().unwrap_or(&q.id)).to_owned(),
        |r| safe(name_of(r)).to_owned(),
    );
    let buttons = row()
        .gap(space::S2)
        .child(answer(
            &k,
            &send,
            keys::QUESTION_YES,
            "Delete",
            Variant::Destructive,
            FilesOp::ConfirmDelete {},
        ))
        // The safe button takes the focus when the dialog opens.
        .child(
            answer(
                &k,
                &send,
                keys::QUESTION_CANCEL,
                "Cancel",
                Variant::Secondary,
                FilesOp::CancelDelete {},
            )
            .autofocus(),
        );
    let body = col().gap(space::S3).padding(space::S4);
    let press = Rc::clone(&send);
    Dialog::new(keys::QUESTION, format!("Delete {shown}?"))
        .description(
            "Deleting a file is final and cannot be undone: its changes, its history and its checkpoints are removed for good.",
        )
        .child(body.child(buttons))
        .open(true)
        .on_close(move |s: &mut S| press(s, Out::Op(FilesOp::CancelDelete {})))
        .build(&k, layer);
}
