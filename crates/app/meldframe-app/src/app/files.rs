//! The file list page: the rules are `meldframe-app-files`; this is the state they act on and what a gone file does to the app.

use crate::app::App;
use crate::state::Connection;
use meldframe_app_model::{Effect, FilesOp};

impl App {
    pub(crate) fn files(&mut self, op: FilesOp) -> Vec<Effect> {
        let deleted = matches!(op, FilesOp::Deleted {});
        let replaced = matches!(op, FilesOp::Replaced {});
        let fx = meldframe_app_files::apply(&mut self.state.files, op, &mut self.events);
        if deleted {
            self.file_gone();
        } else if replaced {
            // The replica already follows the new file by its own rule (`App::marker`): the connection stays, and what the person was
            // doing in the old one is let go.
            self.drop_text_edit();
            self.select(Vec::new());
        }
        fx
    }

    /// The replica restarted as a file made again under the same id: the page says so, when the person has a file open. A page with no
    /// open file has nothing to say about one.
    pub(crate) fn file_replaced(&mut self, fx: &mut Vec<Effect>) {
        if self.state.files.current.is_some() {
            fx.extend(self.files(FilesOp::Replaced {}));
        }
    }

    /// The file this app holds was deleted: nothing of it is tried again or applied. The
    /// connection halts for good (an app that is halted subscribes to nothing and ignores every op), the edit in progress and the
    /// selection are dropped, and the person is on the list, which says why. The app is replaced when another file is opened.
    fn file_gone(&mut self) {
        self.set_connection(Connection::Halted);
        self.drop_text_edit();
        self.select(Vec::new());
    }
}
