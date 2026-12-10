//! UI-neutral state, actions, effects and events.
//!
//! A front end (the web editor now; a desktop or mobile app or a test harness later) does three things
//! only: read [`AppState`], send [`Action`]s, and carry out the [`Effect`]s it is given. Every type here is
//! plain serialisable data with no UI toolkit (ADR-0008, standard rule U1).
//!
//! The [`App`] is a synchronous, deterministic state machine: it does no I/O, reads no clock and draws
//! nothing. Time comes in as a payload of an action; the transport is an effect the shell carries out. The
//! document lives in a [`meldframe_history::sync::Replica`] inside the app: the confirmed file, plus the person's
//! own pending ops, plus their undo history.
//!
//! An [`Action`] is an input to this layer. It is not a [`meldframe_protocol::Command`]: the command is the
//! change to the file, and the app layer works out the commands from what the person meant.

pub mod answers;
mod app;
pub mod document;
pub mod export;
pub mod export_dialog;
pub mod keys;
pub mod layout;
pub mod link;
pub mod palette;
pub mod pointer_machine;
pub mod properties;
pub mod review;
mod text;
pub mod variables;
mod view_cache;

pub(crate) use meldframe_app_model::{action, effect, event, state};

pub use app::App;
pub use app::palette::Ran as PaletteRan;
pub use layout::canvas::MeasurerBox;
pub use layout::draw::DrawPreview;
pub use layout::drop::Slot as DropSlot;
pub use layout::handle::ResizePreview;
pub use layout::multi::Preview as DropPreview;
pub use link::timing::{ATTEMPT_MS, SILENT_MS};
/// What a front end asks of the access state to draw it (`meldframe_app_access::view`): a person, the counts, a tier line, an open screen.
#[cfg(feature = "access")]
pub use meldframe_app_access::view as access_view;
pub use meldframe_app_model::{
    ASSET_LIST_MAX, ASSET_PAGE, ASSET_PAGE_MAX, Action, AppState, AssetInfo, AssetPage,
    AssetsState, Axis, BindField, BindOption, Checkpoint, CheckpointKind, CheckpointRequest,
    CheckpointRow, CheckpointsStatus, ClientRefusal, CollectionRow, Connection, CreateKind,
    Direction, Effect, Event, ExportDialog, ExportFinding, ExportFormat, ExportState, ExportTarget,
    FieldBinding, FillKind, Frame, FramePreset, History, LayoutNote, MODE_NAME_MAX, ManageDrafts,
    ManageLimits, ManageOp, ManageState, ManageTarget, ModeValue, NameCheck, NameDraft, NameError,
    NameWarning, OutOp, Panel, Panels, Picker, PickerRow, Properties, Property, Removal,
    RenameField, RevertSkip, RevertSkipReason, Sections, ShadowPart, Side, Sides, TextField, Tool,
    TypeHeading, TypedText, VariableEntity, VariableRow, VariableValue, VariablesPanel,
};
pub use meldframe_app_model::{
    AccessAnswer, AccessOp, AccessRequest, AccessScreen, AccessState, AgentsState,
    ApprovalDecision, ApprovalRow, ApprovalsState, GrantAction, GrantRow, GrantStatus, IdpRevoke,
    RevokeInfo, RevokeReason, SessionState, Tier, TierLine,
};
pub use meldframe_app_model::{
    ActivityOp, BatchRef, Confirm, GestureOp, Handle, Overlay, OverlayOp, Point, RightTab,
    TextEdit, TextEditOp,
};
pub use meldframe_app_model::{
    CAPTURE_MAX_BYTES, CaptureAsk, EXPORT_MAX_PIXELS, MAX_SCALE, MIN_SCALE, PNG_MIN_BYTES, PngOp,
    PngPlan, PngSink, PngState, RasterRect, RasterSink, RasterSize, SCALES, Wire,
};
pub use meldframe_app_model::{Camera, CameraOp, Viewport, Wheel, WheelUnit, ZoomCommand};
pub use meldframe_app_model::{
    FileGone, FileQuestion, FileRow, FilesAnswer, FilesOp, FilesRequest, FilesState,
};
pub use meldframe_app_model::{
    ImportAt, ImportEntry, ImportEntryKind, ImportReport, ImportStatus, VariablesExportDialog,
    VariablesImportResult, VariablesIo,
};
pub use meldframe_app_model::{KeyFocus, KeyInput, Modifiers};
pub use meldframe_app_model::{
    PointerButton, PointerCursor, PointerGesture, PointerInput, PointerPhase, PointerState,
};
pub use meldframe_history::sync::LoadError;
pub use meldframe_layout::{StubMeasurer, TextMeasurer};
pub use meldframe_protocol::{ImageFit, VarType};
pub use palette::{Entry as PaletteEntry, KeyResult as PaletteKeyResult, Run as PaletteRun};
pub use pointer_machine::PointerPreview;
