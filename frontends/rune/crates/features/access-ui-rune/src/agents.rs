//! The Connected agents screen: every agent that asked to work in the person's designs, as a row with its state, the three tier lines
//! and the buttons its state allows (Approve and Deny, Revoke, Allow again, Retry). The cap is picked on the lines while a grant is
//! pending or ended and shown, locked, while it is active, because it changes only by ending the grant.
//!
//! The rows, their order, the lines with their words, which line is locked and which buttons a row has (none while an answer is out) are
//! the app layer's (`GrantRow`, `AccessOp::PickTier`, `AccessOp::Grant`); this draws them and sends what a person does.

use crate::bar::Send;
use crate::screen::{Screen, dialog, line, small};
use crate::ui::Out;
use crate::words::{status_words, when};
use crate::{Props, keys};
use meldframe_app::{
    AccessOp, AccessScreen, GrantAction, GrantRow, GrantStatus, Tier, TierLine, access_view,
};
use meldframe_ui_rune::bound::{self, Colour, Theme, colour, radius, space};
use meldframe_ui_rune::controls::{Kit, Switch, Variant};
use meldframe_ui_rune::words::name_of;
use rune::{El, col, row, text};
use std::rc::Rc;

/// The word each tier has in a key.
fn tier_key(tier: Tier) -> &'static str {
    match tier {
        Tier::Read => "read",
        Tier::Change => "change",
        Tier::Delete => "delete",
    }
}

/// The button of an action: its words and how it looks.
fn button_of(action: GrantAction) -> (&'static str, &'static str, Variant) {
    match action {
        GrantAction::Approve => ("approve", "Approve", Variant::Primary),
        GrantAction::Deny => ("deny", "Deny", Variant::Secondary),
        GrantAction::Revoke => ("revoke", "Revoke", Variant::Destructive),
        GrantAction::AllowAgain => ("allow-again", "Allow again", Variant::Primary),
        GrantAction::RetryRevoke => (
            "retry-revoke",
            "Retry telling the sign-in provider",
            Variant::Secondary,
        ),
    }
}

/// One of the three lines: a switch with the words of the tier. The line is the app layer's (`TierLine`), and whether it can be switched.
fn tier_line<S: 'static>(k: &Kit, send: &Send<S>, r: &GrantRow, l: &TierLine) -> El {
    let send = Rc::clone(send);
    let (id, tier, on) = (r.id.clone(), l.tier, !l.granted);
    Switch::new("tier", l.text.clone(), l.granted)
        .disabled(!access_view::can_switch(r, l))
        .on_toggle(move |s: &mut S| {
            send(
                s,
                Out::Op(AccessOp::PickTier {
                    id: id.clone(),
                    tier,
                    on,
                }),
            );
        })
        .build(k)
        .key(keys::grant(&format!("tier-{}", tier_key(l.tier)), &r.id))
}

/// The three tier lines of a row.
fn tiers<S: 'static>(theme: Theme, k: &Kit, send: &Send<S>, r: &GrantRow) -> El {
    let heading = if r.status == GrantStatus::Active {
        "What this agent may do"
    } else {
        "What this agent may do, if you allow it"
    };
    col()
        .key(keys::grant("tiers", &r.id))
        .role("group")
        .label(heading)
        .w_full()
        .gap(space::S1)
        .child(line(
            theme,
            keys::grant("tiers-title", &r.id),
            heading,
            Colour::TextSecondary,
        ))
        .children(r.lines.iter().map(|l| tier_line(k, send, r, l)))
}

/// One agent. Its buttons are named for it, so a list of rows has a distinct name for each.
fn grant_row<S: 'static>(props: Props<'_>, k: &Kit, send: &Send<S>, r: &GrantRow) -> El {
    let theme = props.theme;
    let name = name_of(&r.label).to_owned();
    let zone = props.utc_offset_min;
    let mut times = vec![format!("Asked {}", when(r.created_at_ms, zone))];
    if let Some(at) = r.last_used_at_ms {
        times.push(format!("Last used {}", when(at, zone)));
    }
    if let Some(at) = r.revoked_at_ms {
        times.push(format!("Ended {}", when(at, zone)));
    }
    let buttons = row()
        .key(keys::grant("buttons", &r.id))
        .w_full()
        .gap(space::S2)
        .justify_end()
        .flex_wrap()
        .children(r.can.iter().map(|a| {
            let (word, words, variant) = button_of(*a);
            small(
                k,
                send,
                keys::grant(word, &r.id),
                words,
                &name,
                variant,
                AccessOp::Grant {
                    id: r.id.clone(),
                    action: *a,
                },
            )
        }));
    col()
        .key(keys::grant("grant", &r.id))
        .role("group")
        .label(name.clone())
        .w_full()
        .gap(space::S2)
        .px(space::S3)
        .py(space::S3)
        .radius(radius::MD)
        .border(1.0, colour(theme, Colour::Hairline))
        .fill(colour(theme, Colour::Field))
        .child(
            row()
                .w_full()
                .gap(space::S3)
                .justify_between()
                .child(
                    text(name)
                        .key(keys::grant("label", &r.id))
                        .font(bound::label_strong())
                        .color(colour(theme, Colour::TextStrong))
                        .wrap_anywhere()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(
                    text(status_words(r))
                        .key(keys::grant("state", &r.id))
                        .font(bound::label())
                        .color(colour(theme, Colour::TextSecondary))
                        .wrap_anywhere()
                        .max_w(bound::size::ACTIVITY * 0.5),
                ),
        )
        .child(
            text(times.join(" \u{b7} "))
                .key(keys::grant("times", &r.id))
                .font(bound::caption())
                .color(colour(theme, Colour::TextMuted))
                .wrap_anywhere(),
        )
        .child(tiers(theme, k, send, r))
        .child(buttons)
}

/// The Connected agents dialog, in `layer` while the app layer says the screen is open.
pub fn agents_dialog<S: 'static>(
    props: Props<'_>,
    send: impl Fn(&mut S, Out) + 'static,
    layer: &mut Vec<El>,
) {
    let send: Send<S> = Rc::new(send);
    let k = bound::shared_kit(props.theme);
    let a = &props.access.agents;
    let rows = a
        .rows
        .iter()
        .map(|r| grant_row(props, &k, &send, r))
        .collect();
    dialog(
        Screen {
            which: AccessScreen::Agents,
            key: keys::AGENTS,
            title: "Connected agents",
            words: "An agent asks before it works in your designs. It holds only what you allow, and you can end that at any time.",
            open: a.open,
            loaded: a.loaded,
            failed: a.error.is_some(),
            empty: "No agent has asked to work in your designs yet.",
            rows,
            props,
        },
        &k,
        &send,
        layer,
    );
}
