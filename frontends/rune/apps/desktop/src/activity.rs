//! The Activity tab of the right card (E8.3.6): the panel of `activity-ui-rune` drawn from `AppState` as the body of the card's second tab.
//!
//! The panel shows the lanes of each actor, their batches, the review buttons, Revert and Restore behind a question, and the
//! checkpoints, from `AppState::activity`, `checkpoints`, `checkpoints_status`, `can_create_checkpoint` and `confirm`. Which tab is open
//! is the app layer's (`AppState::right_tab`): a press on a tab is `Action::Activity` with `SetTab` (the layout sends it), and the app
//! layer asks for the newest batches when the tab opens.
//!
//! The shell keeps only what the crate asks the host to keep (`PanelUi`: which lanes the person opened or folded, the line the status
//! region says), tells it what was sent (`PanelUi::sent`) and what happened (`PanelUi::saw`, with the events of each dispatch, only
//! while the panel is on screen, as the web panel's own state lives and dies with the panel), and turns `Out` into an action.
//!
//! Not done here: the line of the status region is not cleared after `duration::NOTICE` (the shell has no timer that wakes an idle
//! window; the line stays until the next change of it or until the tab is left), and the times of the batches are written in UTC
//! (`State::set_utc_offset_min` takes the zone, and nothing reads the system's zone yet).

use crate::State;
use activity_ui_rune::{Out, Props, panel};
use meldframe_app::{AppState, RightTab};
use meldframe_ui_rune::THEME;
use rune::{El, el};

/// Whether the right card draws the Activity body: the card is open and on the Activity tab.
pub(crate) fn shown(app: &AppState) -> bool {
    app.panels.properties && app.right_tab == RightTab::Activity
}

/// The panel, with the question before a Revert or a Restore left in `layer`.
fn build(state: &State, layer: &mut Vec<El>) -> El {
    let s = state.app.state();
    panel(
        Props {
            theme: THEME,
            activity: &s.activity,
            checkpoints: &s.checkpoints,
            can_create: s.can_create_checkpoint,
            status: s.checkpoints_status,
            own: state.actor(),
            confirm: s.confirm.as_ref(),
            ui: &state.panels.activity,
            utc_offset_min: state.utc_offset_min,
        },
        |s: &mut State, out| match out {
            Out::Lane { actor, open } => s.panels.activity.set_lane(&actor, open),
            Out::Action(action) => {
                s.panels.activity.sent(&action);
                s.act(action);
            }
        },
        layer,
    )
}

/// The body of the Activity tab; the question goes in `layer`. Where the tab is not on screen it is an empty element and no panel is
/// built, except while the app layer holds a question (`confirm`): the question is the app layer's state and holds the plain keys
/// (`App::modal_open`), so its dialog stays on screen when the card folds, as the dialogs of the Variables section do, and the
/// panel is built for the dialog and its body thrown away.
pub(crate) fn body(state: &State, layer: &mut Vec<El>) -> El {
    if shown(state.app.state()) {
        build(state, layer)
    } else {
        if state.app.state().confirm.is_some() {
            drop(build(state, layer));
        }
        el().key("activity-panel")
    }
}
