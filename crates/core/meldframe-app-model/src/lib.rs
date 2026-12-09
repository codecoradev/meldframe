//! The plain data of the app layer: [`Action`] in, [`Effect`] and [`Event`] out, and the [`AppState`] a front
//! end reads. Every type is serialisable data with no UI toolkit (ADR-0008, standard rule U1). The state
//! machine that uses them is `meldframe-app`, which re-exports all of this; this crate only keeps that one
//! under the size ceiling. It holds few rules, each a plain function of its data. The code is conversions (`From`: what
//! `Feed::view` of `meldframe-activity` gives, a `BatchPage`), `Frame::observe` (a plain mapping of a frame to the
//! feed's calls), the classification of an action (`Action::is_activity`, `Action::only_activity`, `Action::is_assets`, `Action::is_checkpoint`),
//! and the one real rule set, the transitions of the image picker's list (`AssetsState`: which answer is taken, what a
//! page has to look like, the cap on the list). The rules of the other screens are in `meldframe-app`.

pub mod action;
mod action_new;
pub mod assets;
pub use meldframe_camera as camera;
mod classify;
pub mod effect;
pub mod event;
pub mod gesture;
pub mod key;
pub mod layers;
pub mod layout;
pub mod limits;
pub mod overlay;
pub mod pointer;
pub mod preset;
pub mod property;
pub mod state;
pub mod text_edit;
pub mod text_field;

pub use meldframe_app_export_model::{export, raster};
pub use meldframe_app_panels_model as panels;
pub use meldframe_app_panels_model::{
    access::*, activity::*, actor::*, checkpoint::*, confirm::*, frame::Frame, manage::*,
    variables::*, variables_io::*, wire::*,
};
// The module paths the Rune shells name (`meldframe_app_model::wire::Wire` and friends) keep working: the
// modules themselves are re-exported, so a path through the old spelling finds the same items.
pub use meldframe_app_panels_model::{
    access, activity, actor, checkpoint, confirm, frame, manage, variables, variables_io, wire,
};

pub use action::{Action, CreateKind, FramePreset, Property};
pub use assets::{ASSET_LIST_MAX, ASSET_PAGE, ASSET_PAGE_MAX, AssetInfo, AssetPage, AssetsState};
pub use effect::{Effect, OutOp};
pub use event::{Event, RevertSkip, RevertSkipReason};
pub use export::{ExportDialog, ExportFinding, ExportFormat, ExportState, ExportTarget};
pub use gesture::{GestureOp, Handle, Point};
pub use key::{KeyFocus, KeyInput, Modifiers};
pub use layers::LayerRow;
pub use layout::{Axis, Direction, LayoutNote, Side, Sides};
pub use limits::AppLimits;
pub use meldframe_app_access_model::{ops::*, vocab::*};
pub use meldframe_camera::{Camera, CameraOp, Viewport, Wheel, WheelUnit, ZoomCommand};
pub use overlay::{Overlay, OverlayOp};
pub use pointer::{
    PointerButton, PointerCursor, PointerGesture, PointerInput, PointerPhase, PointerState,
};
pub use property::FillKind;
pub use raster::{
    CAPTURE_MAX_BYTES, CaptureAsk, EXPORT_MAX_PIXELS, MAX_SCALE, MIN_SCALE, PNG_MIN_BYTES, PngOp,
    PngPlan, PngSink, PngState, RasterRect, RasterSink, RasterSize, SCALES, Secret,
};
pub use state::{
    AppState, ClientRefusal, Connection, FieldBinding, History, Panel, Panels, Properties,
    Sections, Tool,
};
pub use text_edit::{TextEdit, TextEditOp};
pub use text_field::{CellPart, ShadowPart, TextField, TypedText};
