//! The field over the node: a multi-line `rune_kit::TextArea` at the node's box on the canvas, on the draft of [`TextUi`].
//!
//! What it sends, and when (the app layer decides what each comes to, `crate::lib` says what is not proven):
//! - a keystroke, a paste, a cut or marked text: nothing (the draft changes and no action is made);
//! - Cmd or Ctrl and Return, or leaving the field: `Action::TextEdit` with `Commit` and the draft's text. The app layer ignores a
//!   second commit (the blur that follows a Return) because the edit is closed by the first;
//! - Escape: `Action::TextEdit` with `Cancel`.
//!
//! Return and Escape that arrive while an input method has marked text belong to the input method: Rune consumes them before the
//! field's handlers, so the field never commits or cancels in the middle of a composition (`tests/compose.rs` holds it).

use crate::draft::TextUi;
use crate::style::text_style;
use meldframe_app::{Action, App, TextEditOp};
use meldframe_ui_rune::bound::{self, Colour as C, Theme, colour, size};
use rune::{El, Key, TextEdit, el};
use rune_kit::{TextArea, TextAreaMetrics};
use std::rc::Rc;

/// The key of the layer that holds the field, over the canvas.
pub const LAYER_KEY: &str = "text-layer";
/// The key of the box the field is drawn in, at the node's rectangle.
pub const FIELD_KEY: &str = "text-field";
/// The key of the element that has the focus while the field is edited: the editor Rune's multi-line field draws inside the box
/// (`Tx::focused` is this key). The shell tells the app layer that this focus is a field, which owns every key.
pub const INPUT_KEY: &str = "input";
/// The accessible name of the field.
pub const NAME: &str = "Edit text";
/// The most lines the field grows to before it scrolls inside its box.
const MAX_LINES: usize = 200;

/// The layer with the field, for the edit the app layer has open; none when no edit is open, when the draft is not for that
/// edit's node (call [`TextUi::sync`] after a dispatch) or when the node has no box on the canvas. The layer covers the canvas
/// it is a child of and takes no press itself, so a press outside the field reaches the canvas.
///
/// `edit` is where the host keeps the draft in its state (`|s| s.ui.edit_mut()`), `send` is what the host does with an action.
pub fn field<S: 'static>(
    ui: &TextUi,
    app: &App,
    theme: Theme,
    edit: fn(&mut S) -> &mut TextEdit,
    send: impl Fn(&mut S, Action) + 'static,
) -> Option<El> {
    let state = app.state();
    let open = state.text_edit.as_ref()?;
    if ui.id() != Some(open.id.as_str()) {
        return None;
    }
    let world = app.world_rect(&open.id)?;
    let style = text_style(app, &open.id);
    let at = meldframe_camera::rect_to_screen(&state.camera, &world);
    // At least one line and at least a hit area (24 points) in each direction, so a node smaller than that is still easy to hit.
    let line = style.line_px();
    let floor = line.max(size::CONTROL_SM);
    let (width, height) = ((at.w as f32).max(floor), (at.h as f32).max(floor));

    let mut kit = (*bound::shared_kit(theme)).clone();
    kit.c.bg_base = colour(theme, C::Surface);
    kit.c.text_base = colour(theme, C::Text);
    kit.c.text_faint = colour(theme, C::TextMuted);
    kit.metrics.text_area = Some(TextAreaMetrics {
        style,
        padding: 0.0,
    });
    kit.metrics.text_area_min_height = Some(height);

    let (id, send) = (open.id.clone(), Rc::new(send));
    let commit = {
        let (id, send) = (id.clone(), send.clone());
        Rc::new(move |s: &mut S| {
            let text = edit(s).text.clone();
            send(
                s,
                Action::TextEdit {
                    op: TextEditOp::Commit {
                        id: id.clone(),
                        text,
                    },
                },
            );
        })
    };
    let (on_submit, on_blur) = (commit.clone(), commit);
    let cancel = move |s: &mut S| {
        send(
            s,
            Action::TextEdit {
                op: TextEditOp::Cancel {},
            },
        );
    };
    let area = TextArea::new(ui.edit())
        .label(NAME)
        .rows(1)
        .max_height(line * MAX_LINES as f32)
        .width(Some(width))
        .on_edit(edit)
        .on_submit(move |s: &mut S, _| on_submit(s))
        .on_blur(move |s: &mut S, _| on_blur(s))
        .on_key(move |s: &mut S, ev, _| match ev.key {
            Key::Escape => {
                cancel(s);
                true
            }
            // Rune's multi-line field submits on a plain Return (it is made for a chat box); here Return is a line break and the
            // commit is Command or Control and Return, as in the web copy.
            Key::Enter if !(ev.mods.cmd || ev.mods.ctrl) => {
                edit(s).insert("\n");
                true
            }
            _ => false,
        })
        .build(&kit);
    let placed = el()
        .key(FIELD_KEY)
        .pin(Some(at.x as f32), Some(at.y as f32), None, None)
        .child(area);
    Some(
        el().key(LAYER_KEY)
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .child(placed),
    )
}
