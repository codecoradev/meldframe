//! The panels' plain data of the app layer: the activity feed, the checkpoints and their confirmations, the
//! variables panel and its import/export view, the manage and access screens, and the small shared primitives
//! they carry ([`Frame`], [`ActorView`], the [`Wire`] number rules). Split from `meldframe-app-model` (E3.6
//! slice 6) so that crate stays under the size ceiling; `meldframe-app-model` re-exports all of it, and nothing
//! outside the two crates names this one. It holds few rules, each a plain function of its data.

pub mod access;
pub mod activity;
pub mod actor;
pub mod checkpoint;
pub mod confirm;
pub mod frame;
pub mod manage;
pub mod variables;
pub mod variables_io;
pub mod wire;

pub use access::{AccessState, AgentsState, ApprovalRow, ApprovalsState, GrantRow};
pub use activity::{
    ActivityLane, ActivityRun, ActivityState, BatchHeader, BatchPage, BatchRef, BatchRow,
    BatchStatus, BatchSummary, LaneKind, LaneState, ReviewState, TouchRing,
};
pub use actor::{ActorTone, ActorView};
pub use checkpoint::{
    Checkpoint, CheckpointKind, CheckpointRequest, CheckpointRow, CheckpointsStatus,
};
pub use confirm::{ActivityOp, Confirm, RightTab};
pub use frame::Frame;
pub use manage::{
    MODE_NAME_MAX, ManageDrafts, ManageLimits, ManageOp, ManageState, ManageTarget, NameCheck,
    NameDraft, NameError, NameWarning, Removal, RenameField,
};
pub use variables::{
    BindField, BindOption, CollectionRow, ModeValue, Picker, PickerRow, TypeHeading,
    VariableEntity, VariableRow, VariableValue, VariablesPanel,
};
pub use variables_io::{
    IMPORT_MAX_VARIABLES, ImportAt, ImportEntry, ImportEntryKind, ImportReport, ImportStatus,
    VariablesExportDialog, VariablesImportResult, VariablesIo,
};
pub use wire::{MAX_SAFE_INT, Wire};
