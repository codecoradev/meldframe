//! The view state the host holds for the dialog, and what the host does with each request the dialog makes: [`ExportUi::handle`].
//!
//! The dialog's own contents are the app layer's (`ExportState::dialog`: the HTML, the stylesheet, the report, the limit and the
//! names of the files, built while it is open and again when the file changes), and the PNG's plan is the app layer's too; this holds
//! what is only the view's, which starts again for every dialog, as the web copy's `ui.ts` does: a dialog that opened, closed or
//! moved to another frame starts on the HTML tab, shows the HTML file and says nothing. The host tells `ExportUi` what the app layer holds
//! by calling [`ExportUi::sync`] after every dispatch, whoever made it; a close that went through [`ExportUi::handle`] is forgotten
//! at once, and one that did not (a palette command) only by a `sync` made while the dialog is closed.

use crate::out::Out;
use crate::state::{Said, Shown, View};
use crate::words::{self, File, file_of};
use meldframe_app_model::{Action, ActivityOp, ExportDialog, Panel, RightTab};
use meldframe_io_core::{Clipboard, Copied, FileSave, IoError, SaveRequest, Saved};

/// The platform services a request goes to (rule L6): the file dialog and the clipboard.
#[derive(Clone, Copy)]
pub struct Io<'a> {
    pub files: &'a dyn FileSave,
    pub clipboard: &'a dyn Clipboard,
}

impl std::fmt::Debug for Io<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Io")
    }
}

/// The view state the host holds for the dialog, and the frame it is for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportUi {
    frame: Option<String>,
    view: View,
}

impl ExportUi {
    /// What the dialog of `frame` shows: the view as it is while `frame` is the one it was made for, else the start (a dialog that
    /// moved to another frame is a new one).
    pub fn view_for(&self, frame: &str) -> View {
        if self.frame.as_deref() == Some(frame) {
            self.view.clone()
        } else {
            View::default()
        }
    }

    /// The host calls this after each dispatch with the dialog the app layer holds now: a dialog that closed, or moved to another
    /// frame, starts again the next time (so the next one does not show the last one's tab or its "copied"), and one that has an error
    /// says nothing of the last copy or save.
    pub fn sync(&mut self, dialog: Option<&ExportDialog>) {
        let frame = dialog.map(|d| d.frame.as_str());
        if self.frame.as_deref() != frame {
            self.frame = frame.map(str::to_owned);
            self.view = View::default();
        }
        // A dialog that gained an error (an agent's change made the file too large) has no file: what the last copy or save said was
        // about a file that is gone.
        if dialog.is_some_and(|d| d.error.is_some()) {
            self.say(None);
        }
    }

    /// Put `said` on the line, and forget the copy that was under way: a line that says something else is no longer that copy's.
    fn say(&mut self, said: Option<Said>) {
        self.view.said = said;
        self.view.copying = None;
    }

    /// The platform's late answer to a copy it said was pending (`Copied::Pending(ticket)`): the line says it is done or why it is not.
    /// It is the line of that copy only: when the dialog closed, moved to another frame, showed another file or said something else
    /// since, or another copy was asked for, the answer is for a line that is gone and nothing changes. True when the line changed.
    pub fn settle_copy(&mut self, ticket: u64, result: Result<(), IoError>) -> bool {
        let Some((_, name)) = self.view.copying.take_if(|(t, _)| *t == ticket) else {
            return false;
        };
        self.view.said = Some(match result {
            Ok(()) => Said {
                ok: true,
                text: format!("{name} copied."),
            },
            Err(e) => Said {
                ok: false,
                text: words::copy_failed(e).to_owned(),
            },
        });
        true
    }

    /// A request that closes the dialog (the Close buttons, Escape, a press on the scrim, Review) starts the view again at once, so a
    /// dialog opened again for the same frame is a new one even when the host has not called [`Self::sync`] between the close and the
    /// open. A close that does not go through [`Self::handle`] (a palette command that dispatches `CloseExport` itself) is seen by
    /// `sync` only, and only by one that runs while the dialog is closed: the host calls it after every dispatch, and if it does not,
    /// a dialog that opens again for the same frame shows the last one's tab, file and line (a `sync` after the open cannot tell).
    fn forget_if_closing(&mut self, actions: &[Action]) {
        if actions.iter().any(|a| matches!(a, Action::CloseExport {})) {
            self.frame = None;
            self.view = View::default();
        }
    }

    /// The file a Copy or a Save is about: the one the view shows, of the dialog the app layer holds now. None when there is no dialog,
    /// when the dialog has an error (the app layer could not build the file: too large, or the frame is gone) or when the file text is
    /// empty. The disabled buttons are not the only check: an agent's change can make the file too large between the last draw and the
    /// press, and a request then would put "" on the clipboard and save a file of 0 bytes under a name, saying it was saved.
    fn file<'d>(&self, dialog: Option<&'d ExportDialog>) -> Option<File<'d>> {
        let d = dialog.filter(|d| d.error.is_none())?;
        Some(file_of(d, self.view.shown)).filter(|f| !f.text.is_empty())
    }

    /// What the host does with a request: the view state it changes, the platform service it goes to, and the actions it hands the
    /// app layer, in order. `dialog` is the dialog the app layer holds now.
    pub fn handle(&mut self, out: Out, dialog: Option<&ExportDialog>, io: Io<'_>) -> Vec<Action> {
        self.sync(dialog);
        match out {
            Out::Action(a) => {
                self.forget_if_closing(std::slice::from_ref(&a));
                vec![a]
            }
            Out::Tab(tab) => {
                self.view.tab = tab;
                Vec::new()
            }
            Out::Shown(shown) => {
                self.view.shown = shown;
                self.say(None);
                Vec::new()
            }
            // A change of the style shows the HTML file again, and what the last copy said no longer holds.
            Out::Format(format) => {
                self.view.shown = Shown::Html;
                self.say(None);
                vec![Action::SetExportFormat { format }]
            }
            Out::Copy => {
                if let Some(file) = self.file(dialog) {
                    let name = file.name;
                    match io.clipboard.copy_text(file.text) {
                        Ok(Copied::Done) => self.say(Some(Said {
                            ok: true,
                            text: format!("{name} copied."),
                        })),
                        // The platform has not answered: the line says so, and the answer comes to `settle_copy`.
                        Ok(Copied::Pending(ticket)) => {
                            self.say(Some(Said {
                                ok: true,
                                text: format!("Copying {name}…"),
                            }));
                            self.view.copying = Some((ticket, name.to_owned()));
                        }
                        Err(e) => self.say(Some(Said {
                            ok: false,
                            text: words::copy_failed(e).to_owned(),
                        })),
                    }
                }
                Vec::new()
            }
            Out::Save => {
                if let Some(file) = self.file(dialog) {
                    let request = SaveRequest {
                        suggested: file.name,
                        mime: file.mime,
                        bytes: file.text.as_bytes(),
                    };
                    let said = match io.files.save(request) {
                        Ok(Saved::Done) => Some(Said {
                            ok: true,
                            text: format!("{} saved.", file.name),
                        }),
                        // A browser download: the page started it and never hears whether the file landed.
                        Ok(Saved::Started) => Some(Said {
                            ok: true,
                            text: format!("Download of {} started.", file.name),
                        }),
                        // The person closed the dialog: nothing was written and nothing needs saying.
                        Ok(Saved::Cancelled) => None,
                        Err(e) => Some(Said {
                            ok: false,
                            text: words::save_failed(e).to_owned(),
                        }),
                    };
                    self.say(said);
                }
                Vec::new()
            }
            // The dialog closes and the right card shows the Activity tab.
            Out::Review => {
                let actions = vec![
                    Action::CloseExport {},
                    Action::SetPanel {
                        panel: Panel::Properties,
                        open: true,
                    },
                    Action::Activity {
                        op: ActivityOp::SetTab {
                            tab: RightTab::Activity,
                        },
                    },
                ];
                self.forget_if_closing(&actions);
                actions
            }
        }
    }
}
