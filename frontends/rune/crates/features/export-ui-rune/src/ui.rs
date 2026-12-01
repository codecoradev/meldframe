//! What the dialog remembers, as plain data the host holds (the tab, the file shown and the line the last copy or save said), and what
//! the host does with each request the dialog makes: [`ExportUi::handle`].
//!
//! The dialog's own contents are the app layer's (`ExportState::dialog`: the HTML, the stylesheet, the report, the limit and the
//! names of the files, built while it is open and again when the file changes), and the PNG's plan is the app layer's too; this holds
//! what is only the view's, which starts again for every dialog, as the web copy's `ui.ts` does: a dialog that opened, closed or
//! moved to another frame starts on the HTML tab, shows the HTML file and says nothing.

use crate::Out;
use crate::words::{self, file_of};
use meldframe_app_model::{Action, ActivityOp, ExportDialog, Panel, RightTab};
use meldframe_io_core::{Clipboard, FileSave, SaveRequest, Saved};

/// The tab of the dialog.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Html,
    Png,
}

/// The file the HTML tab shows, copies and saves: the document, or the stylesheet that goes with the Tailwind form.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Shown {
    #[default]
    Html,
    Css,
}

/// The line the last copy or save said: whether it worked, and in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub ok: bool,
    pub text: String,
}

/// The view state of the dialog: what it shows apart from the app layer's contents.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct View {
    pub tab: Tab,
    pub shown: Shown,
    pub said: Option<Said>,
}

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
    /// frame, starts again the next time (so the next one does not show the last one's tab or its "copied").
    pub fn sync(&mut self, dialog: Option<&ExportDialog>) {
        let frame = dialog.map(|d| d.frame.as_str());
        if self.frame.as_deref() != frame {
            self.frame = frame.map(str::to_owned);
            self.view = View::default();
        }
    }

    /// What the host does with a request: the view state it changes, the platform service it goes to, and the actions it hands the
    /// app layer, in order. `dialog` is the dialog the app layer holds now.
    pub fn handle(&mut self, out: Out, dialog: Option<&ExportDialog>, io: Io<'_>) -> Vec<Action> {
        self.sync(dialog);
        match out {
            Out::Action(a) => vec![a],
            Out::Tab(tab) => {
                self.view.tab = tab;
                Vec::new()
            }
            Out::Shown(shown) => {
                self.view.shown = shown;
                self.view.said = None;
                Vec::new()
            }
            // A change of the style shows the HTML file again, and what the last copy said no longer holds.
            Out::Format(format) => {
                self.view.shown = Shown::Html;
                self.view.said = None;
                vec![Action::SetExportFormat { format }]
            }
            Out::Copy => {
                if let Some(d) = dialog {
                    let file = file_of(d, self.view.shown);
                    self.view.said = Some(match io.clipboard.copy_text(file.text) {
                        Ok(()) => Said {
                            ok: true,
                            text: format!("{} copied.", file.name),
                        },
                        Err(e) => Said {
                            ok: false,
                            text: words::copy_failed(e).to_owned(),
                        },
                    });
                }
                Vec::new()
            }
            Out::Save => {
                if let Some(d) = dialog {
                    let file = file_of(d, self.view.shown);
                    let request = SaveRequest {
                        suggested: file.name,
                        mime: file.mime,
                        bytes: file.text.as_bytes(),
                    };
                    self.view.said = match io.files.save(request) {
                        Ok(Saved::Done) => Some(Said {
                            ok: true,
                            text: format!("{} saved.", file.name),
                        }),
                        // The person closed the dialog: nothing was written and nothing needs saying.
                        Ok(Saved::Cancelled) => None,
                        Err(e) => Some(Said {
                            ok: false,
                            text: words::save_failed(e).to_owned(),
                        }),
                    };
                }
                Vec::new()
            }
            // The dialog closes and the right card shows the Activity tab.
            Out::Review => vec![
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
            ],
        }
    }
}
