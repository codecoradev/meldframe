//! The access screens of the editor root (ADR-0022 slice 19b, Rune web): the bar of Approvals, Connected agents and Sign out for a signed-in person, and the two
//! screens it opens, from `access-ui-rune`, drawn from `AppState::access`.
//!
//! Who is signed in, the lists, the rows and what a press comes to are the app layer's (`meldframe-app-access`): a press is an
//! `Action::Access` (`Out::action`), the app layer asks the server through `Effect::Access`, and the browser half of the network
//! (`meldframe-net-web`) carries the request out and hands the raw answer back as `Wire::Access`. The shell keeps the one thing the
//! crate asks of its host (the line the status region says, which the events of each dispatch feed, `PanelsUi::saw`) and asks the
//! server who is signed in once the browser half has started (`link_web.rs`), so a person who signs in elsewhere and comes
//! back is known before anything is drawn.
//!
//! The bar is drawn for a person only (`meldframe_app::access_view::is_person`), so a page opened with a development token, which is an agent, has
//! none, and neither has a page with no server. The screens are mounted in the layer above the page whether the card shows or not, as
//! the other dialogs are, and the app layer's `dialog_open` keeps the plain keys from the canvas while one is open.
//!
//! The way back to the sign-in: a person who was signed in and is not any more (Sign out, a `401` from any route, or the answer to the
//! question the app layer asks when a connection is lost while signed in, `App::connection_lost`) leaves the editor. The gate is the
//! platform's page (`web/boot.js`), so the shell only tells its host, once, with the hook of [`State::set_on_signed_out`]; the browser
//! page loads itself again, and its gate asks the server who is signed in before it starts anything. Nothing happens for a page that
//! never knew a person (a development token, no server), and a session that is signed out from the first answer (a cookie that died
//! between the gate and the app) is the gate's own business and never loops.
//!
//! Not done: the editor has no Sign in button of its own (the gate has it; `AccessOp::SignIn` is carried out by the browser half but
//! nothing here sends it), and the native desktop has no carrier for these requests, so no signed-in person is ever known there and no
//! bar is drawn. What the person had not sent when the session ended is lost with the page, and the hook says how much (the web page
//! keeps the number across the reload and its gate says it in fixed words).
//!
//! Two things the question of a lost connection does that are worth knowing. A `200` answer to it also re-arms the clock of the 5 second
//! read of an open screen and may add one grants or approvals read for it. And a server that alternates `200` and `401` on
//! `/v1/session` can make the page reload on each loss; that needs control of the origin the page is served from.

use crate::State;
use access_ui_rune::{Out, Props, agents_dialog, approvals_dialog, bar};
use meldframe_app::{Event, SessionState};
use rune::El;
use std::rc::Rc;

/// What the host does when the person who was signed in is not any more (the browser page loads itself again, to meet its gate; it is
/// told how many ops of the person's the server had not confirmed, which the reload drops), and whether the app has known a signed-in
/// person since it was made.
#[derive(Default)]
pub(crate) struct SignedOut {
    go: Option<Rc<dyn Fn(usize)>>,
    was_signed_in: bool,
}

impl SignedOut {
    /// The host's hook, kept across a new app (the page's own is the same page).
    pub(crate) fn hook(&self) -> Self {
        SignedOut {
            go: self.go.clone(),
            was_signed_in: false,
        }
    }
}

impl std::fmt::Debug for SignedOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignedOut")
            .field("hooked", &self.go.is_some())
            .field("was_signed_in", &self.was_signed_in)
            .finish()
    }
}

impl State {
    /// Say what the host does when a person who was signed in is signed out (once for each time): the browser page loads itself again.
    /// The hook is told how many ops of the person's the server had not confirmed (`AppState::pending`), so the page can say what the
    /// reload loses: the shell keeps no text of its own for it.
    pub fn set_on_signed_out(&mut self, go: impl Fn(usize) + 'static) {
        self.signed_out.go = Some(Rc::new(go));
    }

    /// Look at the events of a dispatch: a change of the access state that takes a signed-in person to signed out calls the hook.
    pub(crate) fn signed_out_saw(&mut self, events: &[Event]) {
        if !events
            .iter()
            .any(|e| matches!(e, Event::AccessChanged { .. }))
        {
            return;
        }
        match self.app.state().access.session {
            SessionState::SignedIn { .. } => self.signed_out.was_signed_in = true,
            SessionState::SignedOut {} if self.signed_out.was_signed_in => {
                self.signed_out.was_signed_in = false;
                if let Some(go) = &self.signed_out.go {
                    go(self.app.state().pending.len());
                }
            }
            _ => {}
        }
    }
}

fn props(state: &State) -> Props<'_> {
    Props {
        theme: state.theme,
        access: &state.app.state().access,
        ui: &state.panels.access,
        utc_offset_min: state.utc_offset_min,
    }
}

/// A press of the bar or of a screen: the view state hears what was sent, and the app layer gets the action.
fn handle(s: &mut State, out: Out) {
    s.panels.access.sent(&out);
    s.act(out.action());
}

/// The bar, for a person who is signed in.
pub(crate) fn bar_of(state: &State) -> Option<El> {
    bar(props(state), handle)
}

/// The two screens, in `layer` while the app layer says each is open.
pub(crate) fn dialogs(state: &State, layer: &mut Vec<El>) {
    agents_dialog(props(state), handle, layer);
    approvals_dialog(props(state), handle, layer);
}
