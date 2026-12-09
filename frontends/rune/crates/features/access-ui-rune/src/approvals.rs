//! The Approvals screen: what an agent is waiting for the person to allow. A row says who, in which file, what kind of change and what
//! it is about, and offers two answers, Approve once and Deny. There is no third: nothing here lets an agent do more than the one thing
//! it asked for, and an answer is for that one thing only.
//!
//! Which approvals show (pending, not past their time, oldest first, at most 100), when one goes and which answers a row has (none
//! while one is out) are the app layer's (`ApprovalRow`, `AccessOp::Decide`). Never a command, a name or a text of the agent: only the
//! actor, the file, the kind and the node, each made safe where it entered the app layer (rule U9).

use crate::bar::Send;
use crate::screen::{Screen, dialog, line, small};
use crate::ui::Out;
use crate::words::{kind_words, when};
use crate::{Props, keys};
use meldframe_app::{AccessOp, AccessScreen, ApprovalDecision, ApprovalRow};
use meldframe_ui_rune::bound::{self, Colour, colour, radius, space};
use meldframe_ui_rune::controls::{Kit, Variant};
use meldframe_ui_rune::words::name_of;
use rune::{El, col, row, text};
use std::rc::Rc;

/// One request of an agent. The buttons are named for the agent and the thing, so a list of rows has a distinct name for each.
fn approval_row<S: 'static>(props: Props<'_>, k: &Kit, send: &Send<S>, r: &ApprovalRow) -> El {
    let theme = props.theme;
    let zone = props.utc_offset_min;
    let (actor, file) = (
        name_of(&r.actor.name).to_owned(),
        name_of(&r.file).to_owned(),
    );
    let about = format!("{}: {} {}", r.actor.actor, kind_words(&r.kind), r.node_id);
    let buttons = row()
        .key(keys::approval("buttons", &r.id))
        .w_full()
        .gap(space::S2)
        .justify_end()
        .flex_wrap()
        .children(r.can.iter().map(|d| {
            let (word, words, variant) = match d {
                ApprovalDecision::Approve => ("approve", "Approve once", Variant::Primary),
                ApprovalDecision::Deny => ("deny", "Deny", Variant::Secondary),
            };
            small(
                k,
                send,
                keys::approval(word, &r.id),
                words,
                &about,
                variant,
                AccessOp::Decide {
                    id: r.id.clone(),
                    decision: *d,
                },
            )
        }));
    col()
        .key(keys::approval("approval", &r.id))
        .role("group")
        .label(about.clone())
        .w_full()
        .gap(space::S2)
        .px(space::S3)
        .py(space::S3)
        .radius(radius::MD)
        .border(1.0, colour(theme, Colour::Hairline))
        .fill(colour(theme, Colour::Field))
        .child(
            text(format!("{actor} asks to do this in {file}:"))
                .key(keys::approval("who", &r.id))
                .font(bound::label_strong())
                .color(colour(theme, Colour::TextStrong))
                .wrap_anywhere(),
        )
        .child(line(
            theme,
            keys::approval("what", &r.id),
            format!("{} {}", kind_words(&r.kind), r.node_id),
            Colour::TextSecondary,
        ))
        .child(
            text(format!(
                "Asked {} \u{b7} runs out {}",
                when(r.created_at_ms, zone),
                when(r.expires_at_ms, zone)
            ))
            .key(keys::approval("times", &r.id))
            .font(bound::caption())
            .color(colour(theme, Colour::TextMuted))
            .wrap_anywhere(),
        )
        .child(buttons)
}

/// The Approvals dialog, in `layer` while the app layer says the screen is open.
pub fn approvals_dialog<S: 'static>(
    props: Props<'_>,
    send: impl Fn(&mut S, Out) + 'static,
    layer: &mut Vec<El>,
) {
    let send: Send<S> = Rc::new(send);
    let k = bound::shared_kit(props.theme);
    let a = &props.access.approvals;
    let rows = a
        .rows
        .iter()
        .map(|r| approval_row(props, &k, &send, r))
        .collect();
    dialog(
        Screen {
            which: AccessScreen::Approvals,
            key: keys::APPROVALS,
            title: "Approvals",
            words: "These agents were stopped before something that needs your answer. Approve once lets the agent do that one thing; Deny keeps it refused.",
            open: a.open,
            loaded: a.loaded,
            failed: a.error.is_some(),
            empty: "Nothing is waiting for you.",
            rows,
            props,
        },
        &k,
        &send,
        layer,
    );
}
