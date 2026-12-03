//! The empty state of a file with no frame: when it is drawn, its words, and the card over the canvas with at most one button. The
//! container takes no pointer, so the canvas under it still works (a drag with the Frame tool starts anywhere); only the card does.

use crate::keys;
use crate::look::{card, regular, semibold};
use crate::out::{Out, Send};
use meldframe_app_model::Connection;
use meldframe_protocol::{Node, NodeKind};
use meldframe_ui_rune::bound::{self, Colour, Theme, colour, font_size, space};
use meldframe_ui_rune::controls::{Button, Variant};
use rune::{Align, El, col, text};

/// The title of the empty state of a file with no frame.
pub const TITLE: &str = "No frames yet";

/// What to do about it.
pub const TEXT: &str =
    "Press F and drag to draw a frame, or ask an agent connected over MCP to make one.";

/// The label of the one button.
pub const ADD: &str = "Add a frame";

/// True when the file holds a frame. A file without one gets the empty state, even if it has loose shapes or text. This is the web
/// copy's own predicate (`packages/web-feedback/src/empty.ts`); the app layer has no accessor for it, which is a gap named in the
/// crate's docs, not a rule written here.
pub fn has_frames(nodes: &[Node]) -> bool {
    nodes.iter().any(|n| n.kind == NodeKind::Frame)
}

/// Whether the empty state is drawn. `ready` is the canvas having started. While the connection is still `Connecting` the file has not
/// been loaded, so "no frames" would be a guess: the web copy cannot be there (it draws only once its document has loaded), and the
/// app layer has no "file loaded" accessor, which is a gap named in the crate's docs. In every other state the nodes are the last
/// ones the window had, so a file with no frame says so, as the web copy does while it is offline, reconnecting or halted.
pub fn shown(ready: bool, nodes: &[Node], connection: &Connection) -> bool {
    ready && *connection != Connection::Connecting && !has_frames(nodes)
}

/// Whether the button is on. Only a live connection takes an edit: the app layer drops one while the window is offline, reconnecting or
/// halted. The web copy turns the button off only when halted and lets the other two queue an edit; this copy does not offer a press
/// that cannot be answered, which is a difference on purpose.
pub fn can_add(connection: &Connection) -> bool {
    *connection == Connection::Live
}

/// The widest the card gets: 10 steps of the largest space token, the `max-w-80` of the web copy.
const MAX_WIDTH: f32 = 10.0 * space::S6;

/// The empty state of a file with no frame. `can_add` is false while the window is out of step with the server: the app layer ignores
/// edits then, so the button is off.
pub(crate) fn no_frames<S: 'static>(theme: Theme, can_add: bool, send: &Send<S>) -> El {
    let send = send.clone();
    let add = Button::new(keys::ADD_FRAME, ADD)
        .variant(Variant::Primary)
        .disabled(!can_add)
        .on_press(move |s: &mut S| send(s, Out::AddFrame))
        .build(&bound::shared_kit(theme));
    let card = card(theme, keys::EMPTY)
        .role("region")
        .label(TITLE)
        .items_center()
        .w_full()
        .max_w(MAX_WIDTH)
        .child(
            text(TITLE)
                .key("title")
                .role("heading")
                .font(semibold(font_size::TITLE))
                .color(colour(theme, Colour::TextStrong)),
        )
        .child(
            text(TEXT)
                .key("text")
                .font(regular(font_size::BODY))
                .color(colour(theme, Colour::TextSecondary))
                .wrap_anywhere()
                .min_w(0.0)
                .align(Align::Center),
        )
        .child(add);
    col()
        .key("empty")
        .items_center()
        .justify_center()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .padding(space::S6)
        .child(card)
}
