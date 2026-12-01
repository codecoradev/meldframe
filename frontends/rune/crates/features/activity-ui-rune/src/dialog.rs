//! The question the app layer holds before a Revert or a Restore (`AppState::confirm`), drawn as the kit's Dialog.
//!
//! It is a modal surface over a scrim with the words and two buttons, Revert (or Restore) and Cancel, and the focus on Cancel, the safe
//! one, when it opens. The focus rules are the kit's (`meldframe-ui-rune` `tests/focus.rs`): Tab and Shift+Tab cycle over the dialog's controls and the page under
//! it takes neither focus nor press, Escape and a press on the scrim ask for the close (`Action::Activity` `Cancel`), and the focus goes back
//! to the control that had it when the dialog opened (Revert of the batch, Restore of the checkpoint). A batch whose revert would change
//! nothing (`in_effect` false) has the words and a Close button only.
//!
//! The question and whether it is still open are the app layer's: this draws what it says and sends the answers.

use crate::Props;
use crate::batch::Send;
use crate::ui::Out;
use crate::words::{batch_heading, checkpoint_words, same_batch};
use meldframe_app_model::{Action, ActivityOp, BatchRef, Confirm};
use meldframe_ui_rune::bound::space;
use meldframe_ui_rune::controls::{Button, Dialog, Kit, Size, Variant};
use rune::{El, col, row};
use std::rc::Rc;

/// A button of the question that sends `action`; the key is put on the element the kit built.
fn answer<S: 'static>(
    k: &Kit,
    send: &Send<S>,
    key: &'static str,
    label: &str,
    variant: Variant,
    action: Action,
) -> El {
    let send = Rc::clone(send);
    Button::new("button", label)
        .size(Size::Small)
        .variant(variant)
        .on_press(move |s: &mut S| send(s, Out::Action(action.clone())))
        .build(k)
        .key(key)
}

fn cancel() -> Action {
    Action::Activity {
        op: ActivityOp::Cancel {},
    }
}

/// The dialog of the question, put in `layer` when one is being asked. A question about a batch or a checkpoint the panel does not
/// hold draws nothing: the app layer asks only about what it holds.
pub(crate) fn question<S: 'static>(
    props: &Props<'_>,
    k: &Kit,
    send: &Send<S>,
    layer: &mut Vec<El>,
) {
    let Some(confirm) = props.confirm else { return };
    // (title, words, the button that goes ahead, the label of the button that closes)
    let (title, words, yes, closes): (String, &str, Option<El>, &str) = match confirm {
        Confirm::Revert { actor, key_prefix } => {
            let Some(r) = props
                .activity
                .rows
                .iter()
                .find(|r| same_batch(r, actor, key_prefix))
            else {
                return;
            };
            let heading = batch_heading(r);
            let batch = BatchRef {
                actor: actor.clone(),
                key_prefix: key_prefix.clone(),
            };
            if r.in_effect == Some(false) {
                (
                    format!("Revert {heading}"),
                    "Nothing left to revert: every field this batch wrote was written again since, or it was reverted already.",
                    None,
                    "Close",
                )
            } else {
                let go = Action::Activity {
                    op: ActivityOp::ConfirmRevert { batch },
                };
                (
                    format!("Revert {heading}?"),
                    "What its agent wrote last goes back, as a new batch of yours. What others wrote since stays.",
                    Some(answer(
                        k,
                        send,
                        "question-yes",
                        "Revert",
                        Variant::Destructive,
                        go,
                    )),
                    "Cancel",
                )
            }
        }
        Confirm::Restore { id } => {
            let Some(cp) = props.checkpoints.iter().find(|c| c.id == *id) else {
                return;
            };
            let go = Action::Activity {
                op: ActivityOp::ConfirmRestore { id: id.clone() },
            };
            (
                format!("Restore {}?", checkpoint_words(cp)),
                "Restore the file to this point? New changes at the end of the log put it back; nothing is rewritten.",
                Some(answer(
                    k,
                    send,
                    "question-yes",
                    "Restore",
                    Variant::Destructive,
                    go,
                )),
                "Cancel",
            )
        }
    };
    let mut buttons = row().gap(space::S2);
    if let Some(yes) = yes {
        buttons = buttons.child(yes);
    }
    // The safe button takes the focus when the dialog opens.
    buttons = buttons.child(
        answer(
            k,
            send,
            "question-cancel",
            closes,
            Variant::Secondary,
            cancel(),
        )
        .autofocus(),
    );
    // The words are the Dialog's description, which the kit draws under the title and gives the dialog as its description; the body holds
    // the buttons only, as the kit's own scenes do, so that the words are drawn once. (In the accessibility tree they are a label node and
    // the dialog's description, which is the kit's own pattern; what a screen reader says of that is not proven.)
    let body = col().gap(space::S3).padding(space::S4);
    let press = Rc::clone(send);
    Dialog::new("question", title)
        .description(words)
        .child(body.child(buttons))
        .open(true)
        .on_close(move |s: &mut S| press(s, Out::Action(cancel())))
        .build(k, layer);
}
