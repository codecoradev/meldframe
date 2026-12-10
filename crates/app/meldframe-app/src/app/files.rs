//! The file list page: the rules are `meldframe-app-files`; this is the state they act on and what a gone file does to the app.

use crate::app::App;
use crate::state::Connection;
use meldframe_app_model::{Effect, FilesOp};

impl App {
    pub(crate) fn files(&mut self, op: FilesOp) -> Vec<Effect> {
        let gone = matches!(op, FilesOp::Deleted {} | FilesOp::Replaced {});
        let fx = meldframe_app_files::apply(&mut self.state.files, op, &mut self.events);
        if gone {
            self.file_gone();
        }
        fx
    }

    /// The file this app holds is gone (deleted, or made again under the same id): nothing of it is tried again or applied. The
    /// connection halts for good (an app that is halted subscribes to nothing and ignores every op), the edit in progress and the
    /// selection are dropped, and the person is on the list, which says why. The app is replaced when another file is opened.
    fn file_gone(&mut self) {
        self.set_connection(Connection::Halted);
        self.drop_text_edit();
        self.select(Vec::new());
    }
}
