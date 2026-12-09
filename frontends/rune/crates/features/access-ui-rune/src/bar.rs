//! The bar: the way into each screen, and out. Three buttons, Approvals (with the number waiting), Connected agents (with the number
//! of agents that wait for an answer) and Sign out, drawn for a signed-in person and for nobody else.
//!
//! Who is a person is the app layer's (`AppState::access.session`: signed in, with the actor string `person:<id>`). An agent's credential, a
//! development token, a signed-out page and a server that could not say draw no bar, because there is nobody to decide.

use crate::ui::Out;
use crate::{Props, keys};
use meldframe_app::{AccessOp, AccessScreen, GrantStatus, SessionState};
use meldframe_ui_rune::bound::space;
use meldframe_ui_rune::controls::{Button, Kit, Size};
use rune::{El, row};
use std::rc::Rc;

/// How a screen hands a request to the host.
pub type Send<S> = Rc<dyn Fn(&mut S, Out)>;

/// Whether the session is a person's: signed in, with an actor that starts with `person:` (the legacy bar's rule; the app layer takes
/// the actor from the route's answer).
pub fn is_person(session: &SessionState) -> bool {
    matches!(session, SessionState::SignedIn { actor, .. } if actor.starts_with("person:"))
}

fn press<S: 'static>(
    k: &Kit,
    send: &Send<S>,
    key: &'static str,
    label: String,
    op: AccessOp,
) -> El {
    let send = Rc::clone(send);
    Button::new(key, label)
        .size(Size::Small)
        .on_press(move |s: &mut S| send(s, Out::Op(op.clone())))
        .build(k)
}

/// The bar for a person, or nothing. It is a row of its own, which the host places.
pub fn bar<S: 'static>(props: Props<'_>, send: impl Fn(&mut S, Out) + 'static) -> Option<El> {
    let access = props.access;
    if !is_person(&access.session) {
        return None;
    }
    let send: Send<S> = Rc::new(send);
    let k = meldframe_ui_rune::bound::shared_kit(props.theme);
    let waiting = access.approvals.rows.len();
    let asking = access
        .agents
        .rows
        .iter()
        .filter(|r| r.status == GrantStatus::Pending)
        .count();
    let approvals = if waiting > 0 {
        format!("Approvals ({waiting})")
    } else {
        "Approvals".to_owned()
    };
    let agents = if asking > 0 {
        format!("Connected agents ({asking} waiting)")
    } else {
        "Connected agents".to_owned()
    };
    Some(
        row()
            .key(keys::BAR)
            .role("group")
            .label("Access")
            .gap(space::S2)
            .child(press(
                &k,
                &send,
                keys::OPEN_APPROVALS,
                approvals,
                AccessOp::Show {
                    screen: AccessScreen::Approvals,
                },
            ))
            .child(press(
                &k,
                &send,
                keys::OPEN_AGENTS,
                agents,
                AccessOp::Show {
                    screen: AccessScreen::Agents,
                },
            ))
            .child(press(
                &k,
                &send,
                keys::SIGN_OUT,
                "Sign out".to_owned(),
                AccessOp::SignOut { all: false },
            )),
    )
}
