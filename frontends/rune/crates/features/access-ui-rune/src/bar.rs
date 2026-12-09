//! The bar: the way into each screen, and out. Three buttons, Approvals (with the number waiting), Connected agents (with the number
//! of agents that wait for an answer) and Sign out, drawn for a signed-in person and for nobody else.
//!
//! Who is a person and the two counts are the app layer's (`meldframe_app::access_view`): an agent's credential, a development token, a
//! signed-out page and a server that could not say draw no bar, because there is nobody to decide.

use crate::ui::Out;
use crate::{Props, keys};
use meldframe_app::{AccessOp, AccessScreen, access_view};
use meldframe_ui_rune::bound::space;
use meldframe_ui_rune::controls::{Button, Kit, Size};
use rune::{El, row};
use std::rc::Rc;

/// How a screen hands a request to the host.
pub type Send<S> = Rc<dyn Fn(&mut S, Out)>;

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
    if !access_view::is_person(&access.session) {
        return None;
    }
    let send: Send<S> = Rc::new(send);
    let k = meldframe_ui_rune::bound::shared_kit(props.theme);
    let waiting = access_view::approvals_waiting(access);
    let asking = access_view::agents_asking(access);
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
