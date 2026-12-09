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
//! Not done: no sign-in gate (a page that is signed out shows the editor, or the error page of a refused load, and the person signs in
//! by the address `/v1/auth/login`; `AccessOp::SignIn` is carried out by the browser half but nothing here has a button for it), and
//! the native desktop has no carrier for these requests, so no signed-in person is ever known there and no bar is drawn.

use crate::State;
use access_ui_rune::{Out, Props, agents_dialog, approvals_dialog, bar};
use rune::El;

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
