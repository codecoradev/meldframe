//! The file list page of the editor root (ADR-0029, slice 2): the workspace's files as rows, drawn from `AppState::files` by
//! `files-ui-rune` in place of the editor while the app layer says the page is shown, and the way to another file.
//!
//! Which rows there are, the question before a delete, the refusals and the note that the open file is gone are the app layer's
//! (`meldframe-app-files`): a press is an `Action::Files` (`Out::action`), the app layer asks the server through `Effect::Files`, and a
//! shell carries the request out and hands the raw answer back. The shell keeps the one thing the crate asks of its host (the draft of the
//! title being edited, `PanelsUi::files`) and does the two things only a shell can: carry the requests, and open another file.
//!
//! Carrying: on the desktop the network half sends them with the rest of the file's requests (`meldframe-net`); in the browser they go
//! out through `fetch` on the page's own origin with no link (`meldframe_net_web::carry_files`), so a page that started on the list,
//! with no file, can list, make, rename and delete, and the answers come back as `Incoming::Act`. A state with no network keeps them in
//! its outbox.
//!
//! Opening: `Effect::Files` with `FilesRequest::Open` is not a request. On the desktop the shell starts its network half again on the
//! file (a fresh app, as a reload does); in the browser the page is navigated to `?file=<id>`, so the sign-in gate, the load and the
//! socket are the ones a person who followed a link gets.

use crate::State;
use files_ui_rune::{Out, Props, delete_dialog, files_page};
use meldframe_app::{Action, Effect, FilesOp, FilesRequest};
use rune::El;

fn props(state: &State) -> Props<'_> {
    Props {
        theme: state.theme,
        files: &state.app.state().files,
        ui: &state.panels.files,
        utc_offset_min: state.utc_offset_min,
    }
}

/// A press of the page or of the question: the app layer gets the action.
fn handle(s: &mut State, out: Out) {
    s.act(out.action());
}

/// Whether the page of the file list is shown in place of the editor.
pub(crate) fn shown(state: &State) -> bool {
    state.app.state().files.shown
}

/// The page, with the question of a delete left in `layer` while one is asked.
pub(crate) fn page(state: &State, layer: &mut Vec<El>) -> El {
    delete_dialog(props(state), handle, layer);
    files_page(props(state), handle, |s: &mut State| {
        s.panels.files.edit_mut()
    })
}

impl State {
    /// Tell the app layer which file the editor has open (the file this state was asked to open), so that the page's Open on that row
    /// goes back to the editor and Hide has an editor to go back to. A state that started on the list has none.
    pub(crate) fn mark_current(&mut self) {
        let id = self.file.clone();
        self.app.dispatch(Action::Files {
            op: FilesOp::SetCurrent { id },
        });
        self.app.take_events();
    }

    /// Take from `effects` what is the file list's: the open of another file, which this shell does itself, and in the browser every
    /// request of the page, which goes out by `fetch` on the page's own origin. What is left goes to the network half of the file.
    pub(crate) fn take_file_effects(&mut self, effects: Vec<Effect>) -> Vec<Effect> {
        let mut rest = Vec::with_capacity(effects.len());
        for effect in effects {
            match effect {
                Effect::Files {
                    request: FilesRequest::Open { id },
                } => self.open_file(id),
                #[cfg(target_arch = "wasm32")]
                Effect::Files { request } => match self.files_origin.clone() {
                    Some(origin) => meldframe_net_web::carry_files(&origin, &request, |action| {
                        crate::post(crate::Incoming::Act(Box::new(action)));
                    }),
                    None => self.outbox.push(Effect::Files { request }),
                },
                other => rest.push(other),
            }
        }
        rest
    }

    /// Open the file `id`: the page goes to it in the browser, and the desktop starts its network half again on it. A state with no
    /// network half starts again on a fresh empty file of that name.
    fn open_file(&mut self, id: String) {
        #[cfg(target_arch = "wasm32")]
        meldframe_net_web::open_file(&id);
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.file = Some(id.clone());
            if let Some(config) = &mut self.config {
                // The half has not started yet: it starts on this file.
                config.file = id;
                return;
            }
            if let Some(restart) = &mut self.restart {
                restart.config.file = id;
                self.reload();
            } else {
                let actor = self.actor.clone();
                let app = meldframe_app::App::new(&actor, "desktop", 1, Vec::new(), 0)
                    .expect("an empty file loads");
                self.renew(app);
            }
        }
    }
}
