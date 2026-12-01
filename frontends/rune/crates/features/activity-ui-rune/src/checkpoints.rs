//! The checkpoints of this window, newest first, each with Restore.
//!
//! A checkpoint is the file as the server confirmed it after change
//! `seq`; a restore adds new changes at the end of the log and never rewrites it. Restore asks the question first (the app layer holds
//! it, `AppState::confirm`), and the question is the dialog of the panel.

use crate::batch::{Send, small};
use crate::keys;
use crate::ui::Out;
use crate::words::{checkpoint_by, checkpoint_words};
use meldframe_app_model::{Action, ActivityOp, Checkpoint};
use meldframe_ui_rune::bound::{self, Colour, Theme, colour, radius, space};
use meldframe_ui_rune::controls::Kit;
use rune::{El, col, row, text};

/// The list, or the words for an empty one.
pub(crate) fn list<S: 'static>(
    theme: Theme,
    k: &Kit,
    send: &Send<S>,
    checkpoints: &[Checkpoint],
) -> El {
    let c = |role| colour(theme, role);
    let mut list = col().key("checkpoints").w_full().gap(space::S2);
    if checkpoints.is_empty() {
        return list.child(
            text("No checkpoint yet. The server makes one when an agent's run starts, and one goes first before a revert or a restore.")
                .key("checkpoints-empty")
                .font(bound::label())
                .color(c(Colour::TextMuted)),
        );
    }
    for cp in checkpoints {
        let id = |kind: &str| keys::checkpoint(kind, &cp.id);
        let mut card = col()
            .key(id("checkpoint"))
            .role("group")
            .label(checkpoint_words(cp))
            .w_full()
            .gap(space::S2)
            .px(space::S3)
            .py(space::S2)
            .radius(radius::MD)
            .border(1.0, c(Colour::Hairline))
            .fill(c(Colour::Field))
            .child(
                row()
                    .w_full()
                    .gap(space::S2)
                    .justify_between()
                    .child(
                        text(checkpoint_words(cp))
                            .key(id("checkpoint-name"))
                            .font(bound::label_strong())
                            .color(c(Colour::TextStrong))
                            .grow(1.0),
                    )
                    .child(
                        text(format!("After change {}", cp.seq))
                            .key(id("checkpoint-seq"))
                            .font(bound::caption())
                            .color(c(Colour::TextMuted)),
                    ),
            );
        if let Some(by) = checkpoint_by(cp) {
            card = card.child(
                text(by)
                    .key(id("checkpoint-by"))
                    .font(bound::caption())
                    .color(c(Colour::TextMuted)),
            );
        }
        // In a row of its own so that it keeps its own width and does not stretch over the card.
        card = card.child(row().w_full().child(small(
            k,
            send,
            id("restore"),
            "Restore",
            Out::Action(Action::Activity {
                op: ActivityOp::AskRestore { id: cp.id.clone() },
            }),
            true,
        )));
        list = list.child(card);
    }
    list
}
