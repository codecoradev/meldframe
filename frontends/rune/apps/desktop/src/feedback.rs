//! The feedback layer of the editor root (E8.3.3): the banners of the connection, the toast and the empty state of a file with no frame, over the canvas.
//!
//! They are `feedback-ui-rune`, drawn from `AppState::connection`, `pending` and `client_refusal` and from the nodes of the file; a
//! press is a request ([`Out`]) that this file answers for the host.
//!
//! The crate holds no state and reads no clock, so the shell keeps what it asks the host to keep: the toast (`State::toast`, which
//! hears the events of every dispatch in `State::settle`) and a clock. The clock is the wall clock the network half stamps its own
//! actions with (`wall_ms`), because Retry now is `Action::Reconnect` and the app layer compares the time it carries with the
//! ticks of the network half. A test sets it (`State::set_clock`).
//!
//! The answers: Retry now is `Action::Reconnect` (the app layer takes it only while the connection is `Offline`), Add a frame is the
//! palette's New frame entry for the Desktop preset (`App::run_palette`, which centres the frame on the middle of the view and is
//! refused unless the connection is live), Dismiss takes the message away, and Reload loads the file again: a new app and a new start
//! of the network half (`State::reload`), because a halted app ignores everything the server says. A state with no network half has
//! nothing to start, so Reload does nothing there.
//!
//! The toast says what the app layer refused. When the Activity panel is on screen and words that refusal in its own status line,
//! the toast does not say it twice (`covered`). The message goes by itself after `duration::NOTICE`: every poll takes it away when
//! its time is up and asks Rune to wake the window at that moment, since the window would not draw again on its own.
//!
//! Not done here: the words of `Event::OpsDropped` (the crate has none), and the toast's clock is the wall clock, so a clock that
//! steps back only shortens a message (the crate's `tick` clamps it).

use crate::State;
use activity_ui_rune::{About, Tone as ActivityTone, message_for};
use feedback_ui_rune::{ERROR_TITLE_KEY, Failure, Out, Props, error_page, layer, page_for};
use meldframe_app::{Action, Event};
use meldframe_ui_rune::bound::shared_kit;
use meldframe_ui_rune::controls::mount;
use rune::{Cx, El, Tx};

#[cfg(not(target_arch = "wasm32"))]
use meldframe_net::{Config, Problem, Waker};
#[cfg(target_arch = "wasm32")]
use meldframe_net_web::{Problem, Waker, WebConfig as Config};

/// What a restart of the network half needs: the configuration it was started with and the waker it was given (`State::reload`, one
/// for each target, in `link.rs` and `link_web.rs`).
#[derive(Clone)]
pub(crate) struct Restart {
    pub(crate) config: Config,
    pub(crate) wake: Waker,
}

impl std::fmt::Debug for Restart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The configuration holds the token, which no output shows (`Config`'s own `Debug` hides it).
        f.debug_struct("Restart")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

/// The palette entry that makes a frame of the Desktop preset, which is what the empty state's button asks for (a test checks that
/// the palette has it).
#[doc(hidden)]
pub const ADD_FRAME: &str = "preset-desktop";

/// The wall clock in milliseconds, the clock of the network half.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn wall_ms() -> u64 {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

/// The wall clock in milliseconds, the clock of the network half (`Date.now`).
#[cfg(target_arch = "wasm32")]
pub(crate) fn wall_ms() -> u64 {
    meldframe_net_web::now_ms()
}

/// The layer over the canvas: the empty state, the toast and the banners, in one element that fills the canvas and takes no pointer
/// but for what it draws.
pub(crate) fn over_canvas(state: &State) -> El {
    layer(
        Props {
            theme: state.theme,
            state: state.app.state(),
            nodes: state.app.nodes(),
            // The canvas is drawn by the shell itself and has no start that can fail: nothing here says it could not start.
            ready: true,
            canvas_error: None,
            toast: &state.toast,
        },
        answer,
    )
}

/// The error page in place of the editor, while the file has not loaded and the network half says why. It is rooted with `mount` as
/// every page is, so that the focus rules of the kit hold. None when there is nothing to say.
pub(crate) fn failed(state: &State, cx: &mut Cx<State>) -> Option<El> {
    let failure = state.failure()?;
    let page = page_for(&failure, cfg!(debug_assertions));
    Some(mount(
        cx,
        &shared_kit(state.theme),
        error_page(state.theme, &page, answer),
        Vec::new(),
    ))
}

/// What a press of the layer comes to.
fn answer(s: &mut State, out: Out) {
    match out {
        Out::Retry => {
            let now_ms = (s.clock)();
            s.act(Action::Reconnect { now_ms });
        }
        Out::AddFrame => s.add_frame(),
        Out::DismissToast => {
            s.toast.dismiss();
        }
        Out::Reload | Out::TryAgain => s.reload(),
    }
}

impl State {
    /// Why the file did not open, when it has not: the status the network half got for the load, or no answer (status 0). A problem
    /// after the first load is a banner over the editor and not a page, and a state with no network half has none. The server's text
    /// is never kept (`Problem` is a status), so the page has no body of the answer to show.
    pub(crate) fn failure(&self) -> Option<Failure> {
        use crate::Notice;
        if self.loaded {
            return None;
        }
        match self.notice {
            Some(Notice::Net(Problem::Refused { status } | Problem::Server { status })) => {
                Some(Failure::Load {
                    status,
                    body: String::new(),
                })
            }
            _ => None,
        }
    }

    /// Take the focus to the title of the error page when it comes up, as the web page does (the heading is focused and Try again is one
    /// Tab away): the request is made once for each time the page shows, and it waits for the title to be on screen, so a person who
    /// presses a key or a pointer button before it is drawn keeps the focus where they put it. The window calls it from `poll`, as it does
    /// [`State::follow_layers`]. True never.
    pub(crate) fn focus_error_page(&mut self, tx: &mut Tx) -> bool {
        let shown = self.failure().is_some();
        if shown && !self.error_focused {
            tx.focus_when_shown(ERROR_TITLE_KEY, false);
        }
        self.error_focused = shown;
        false
    }

    /// Make a frame of the Desktop preset in the middle of the view, as the palette's entry does (the empty state's button; a test
    /// calls it to skip a network half that may take the connection away between two frames).
    #[doc(hidden)]
    pub fn add_frame(&mut self) {
        self.run_palette(ADD_FRAME);
    }

    /// Say a clock to read for the toast and for Retry now. The default is the wall clock; a test of the toast's time says its own.
    #[doc(hidden)]
    pub fn set_clock(&mut self, clock: fn() -> u64) {
        self.clock = clock;
    }

    /// The words of the toast that is up, if one is (a test hook).
    #[doc(hidden)]
    pub fn toast_text(&self) -> Option<String> {
        self.toast.current().map(|t| t.text.clone())
    }

    /// What the toast says of the events of one dispatch: the last refusal among them, unless a panel that is on screen says it in its
    /// own line: the Activity panel, or an open access screen (Connected agents or Approvals), whose line is worded for its own refusals
    /// and not for a node.
    pub(crate) fn toast_saw(&mut self, events: &[Event]) {
        let covered = meldframe_app::access_view::screen_open(&self.app.state().access)
            || (crate::activity::shown(self.app.state())
                && [About::Other, About::Checkpoint]
                    .into_iter()
                    .filter_map(|about| message_for(events, about))
                    .any(|m| m.tone == ActivityTone::Warning));
        let now = (self.clock)();
        self.toast.saw(events, covered, now);
    }

    /// Take the message away when its time is up, and ask for a wake at the moment it will be. True when it went. `t` is Rune's frame
    /// clock in seconds, which the wake is asked on.
    pub(crate) fn poll_toast(&mut self, t: f64, tx: &mut Tx) -> bool {
        let now = (self.clock)();
        let went = self.toast.tick(now);
        if let Some(at) = self.toast.expires_at() {
            tx.wake_at(t + at.saturating_sub(now) as f64 / 1000.0);
        }
        went
    }
}
