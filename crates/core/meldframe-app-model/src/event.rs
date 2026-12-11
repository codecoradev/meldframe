//! Changes of [`AppState`](crate::AppState), one per change, for a front end that redraws only what moved.

use crate::RightTab;
use crate::VariableEntity;
use crate::overlay::Overlay;
use crate::state::{Connection, Panel, Tool};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Event {
    SelectionChanged {
        ids: Vec<String>,
    },
    ToolChanged {
        tool: Tool,
    },
    PanelChanged {
        panel: Panel,
        open: bool,
    },
    CollapsedChanged {
        id: String,
        collapsed: bool,
    },
    ConnectionChanged {
        connection: Connection,
    },
    HistoryChanged {
        can_undo: bool,
        can_redo: bool,
    },
    /// The unconfirmed ops changed: how many are left.
    PendingChanged {
        count: usize,
    },
    /// The document changed. `optimistic` is true for the person's own edit that the server has not
    /// confirmed; `actor` is then the person's own actor.
    DocumentChanged {
        actor: String,
        optimistic: bool,
    },
    /// The mode picked for a collection changed (`None`: its default mode). Only the view changed.
    ModeChanged {
        collection: String,
        mode: Option<String>,
    },
    /// An action made a collection, a mode or a variable and minted its id, so the front end can find it (the shell
    /// sends no id). Raised once the change is applied, before the refresh of the panel.
    EntityAdded {
        entity: VariableEntity,
        id: String,
    },
    /// The tab of the right card changed (`Action::Activity` with `SetTab`).
    RightTabChanged {
        tab: RightTab,
    },
    /// The overlay of the layout that is open changed (`Action::Overlay`): `None` when none is.
    OverlayChanged {
        overlay: Option<Overlay>,
    },
    /// `AppState::confirm` changed: a question was asked, answered, cancelled or ended with its target.
    ConfirmChanged {},
    /// The row a `CreateCheckpoint` asked for with the request `key` is in the list: the server made it. A row an agent's run
    /// start or another person made says nothing about this request, and a refused request makes none.
    CheckpointMade {
        key: String,
    },
    /// `AppState::camera` or `AppState::viewport` changed (`Action::Camera`): the front end draws the world through the new camera.
    CameraChanged {},
    /// `AppState::pointer` changed (`Action::Pointer`): the hover, the cursor or the gesture. Raised for each move of a gesture
    /// too, as the point it reports is part of it.
    PointerChanged {},
    /// `AppState::text_edit` changed (an edit began, was committed or cancelled, or closed because its node went).
    TextEditChanged {},
    /// `AppState::manage` changed (the shown collection, the question, the rename field, a form or what follows the file).
    ManageChanged {},
    /// A rename of a collection, a mode or a variable was made (`ManageOp::SubmitRename`), from `from` to `to` (both made safe
    /// to show). Raised once the change is applied.
    Renamed {
        entity: VariableEntity,
        from: String,
        to: String,
    },
    /// `AppState::last_actor` took in the attribution of the snapshot (`Action::Attribute`): the layer rows name more
    /// actors.
    AttributionChanged {},
    /// The search text of the Variables panel changed (trimmed).
    VariablesQueryChanged {
        query: String,
    },
    /// `AppState::activity` changed (a batch, a header, a touch, the clock or the selected row).
    ActivityChanged {},
    /// `AppState::assets` changed (the image picker opening or closing, a page of the list arriving, a request failing).
    AssetsChanged {},
    /// `AppState::export` changed (the frame an export acts on, the dialog opening, closing or following the document).
    ExportChanged {},
    /// `AppState::picker` changed (the bind picker opening, its search, its list following the document, the modes or the
    /// selection, or its closing).
    PickerChanged {},
    /// `AppState::variables_io` changed (a dialog opening, closing or following the variables, the result of an import).
    VariablesIoChanged {},
    /// `AppState::access` changed (who is signed in, the agents, the approvals).
    AccessChanged {},
    /// `AppState::files` changed (the page, the rows, the question, the refusal).
    FilesChanged {},
    /// A key (`Action::Key`) was an editor key and the app layer took it: the front end keeps the browser from also acting on it
    /// (`preventDefault`). It is raised in the same dispatch, after the events of what the key did. A key that did nothing the
    /// editor owns (Delete with no selection, an arrow key that moved nothing, Enter with no one text selected) raises none.
    KeyHandled {},
    /// An action could not be carried out; nothing changed. A stable code such as `not_found`.
    Refused {
        code: String,
    },
    /// The server refused an op for now (`retryable`); the app sends it again with the same key. Attempt
    /// number `attempt` (from 1) is under way.
    OpRetry {
        key: String,
        attempt: u32,
    },
    /// The server refused one of the person's ops for good (or the retries ran out); the view went back. The front end words the message.
    /// `node` is the node of a refused removal (a revert or restore that touches a frame ends in one), else `None`.
    OpRejected {
        key: String,
        code: String,
        node: Option<String>,
        retryable: bool,
    },
    /// A reload dropped this many unconfirmed ops: they no longer apply to the new file. The front end
    /// tells the person.
    OpsDropped {
        count: usize,
    },
    /// A revert of a batch was requested: `requested` ops were applied to the person's view and queued for the
    /// server, one by one, so the server may still refuse some (each refusal is an `OpRejected`; the ones that
    /// depend on it fall with it). `skipped` lists what the revert left as it is.
    Reverted {
        requested: usize,
        skipped: Vec<RevertSkip>,
    },
    /// A restore of a checkpoint was requested with `requested` new ops, queued like those of `Reverted`.
    Restored {
        id: String,
        requested: usize,
    },
    /// The list of checkpoints changed (the server said so): how many there are now.
    CheckpointsChanged {
        count: usize,
    },
    /// The server turned this client away for good and the app halted (`Connection::Halted`): `AppState::client_refusal` says why.
    ClientRefused {},
    /// The file and the events no longer fit. The app halts (`Connection::Halted`) and ignores frames and
    /// edits; the shell loads the file again and dispatches `Action::Reload` (or makes a new `App`).
    Diverged {},
}

/// A part of a batch that a revert left alone. `what` is a field name, `place` or `node`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RevertSkip {
    pub node: String,
    pub what: String,
    pub reason: RevertSkipReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub enum RevertSkipReason {
    /// Someone else wrote it after the batch.
    ChangedSince,
    /// It no longer applies to the file.
    NotApplicable,
}

impl Event {
    /// An action that could not be carried out: [`Event::Refused`] with its stable code.
    pub fn refused(code: &str) -> Self {
        Self::Refused {
            code: code.to_owned(),
        }
    }
}
