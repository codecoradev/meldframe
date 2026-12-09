//! The layout of the editor in the Rune front end (E8.3.3): the cards, the tool bar and the status strip, placed from the
//! measures of `DESIGN.md` around the canvas and the panels the host hands it. It is the Rune copy of
//! `packages/web-shell/src/Layout.svelte`. The canvas is the window and the chrome floats over it:
//!
//! - the Layers card on the left, 260 wide, `PANEL_INSET` from the top, the bottom and the left edge, with a header of 52 points
//!   (the file menu's place, the file name and the toggle of the card), and the panel in its body;
//! - one card on the right, 288 wide on the Design tab and 360 on the Activity tab, with the toggle and the names of the two
//!   tabs in its header and the panel of the tab in its body;
//! - a card that is folded is a card 52 points high, `FOLDED_INSET` from the top and the edge, with its toggle in it;
//! - the tool bar at the bottom centre, and the status strip (the connection and the zoom) at the bottom right, clear of the
//!   right card;
//! - the canvas in the room the open cards leave (`measure::reserved`), so that a fit, a handle or a click is never under one.
//!
//! The crate holds no state and no rule (U2): which cards are open, which tool is on, the tab, the history and the zoom are
//! read from [`AppState`] (`panels`, `tool`, `right_tab`, `history`, `camera`), and a press is an [`Action`] handed to the host
//! (`SetTool`, `Undo`, `Redo`, `TogglePanel`). The panels and the canvas are [`Parts`] the host builds, so this crate imports no
//! feature crate (a `ui` crate may not, `docs/architecture.md` section 3b). The panel keys (Option+1 and Option+2) are the app
//! layer's key table (`Action::Key`, `TogglePanel`): the host sends the key and this crate draws what the state says.
//!
//! # Waits for the kit
//!
//! The buttons are the kit's `controls::Button` of `meldframe-ui-rune`, small (28 points), as a toggle where the control is on or
//! off: its six states, its ring from the table, its name and role, and Space and Return both press it. Not built here, and not
//! copied: the 36 point icon buttons of the tool bar and their tooltips (the kit has an `IconButton`, but no icon set to draw the
//! tools with, and no tooltip yet), the File menu in the Layers header (Export and Make a variant), the New frame menu of the tool
//! bar and the menu of the zoom readout: the kit has no menu for them here yet. Each is named at its place. The tabs of the right
//! card are the kit's `controls::Tabs`: the tab the app layer says is open is the selected one, a press is `Action::Activity` with
//! `SetTab`, and the Activity tab carries the count to review that the host hands over in [`Info`] (the panel's crate words it, and
//! this crate imports no feature crate). The help button and the shortcut sheet are E8.3.10, and the command palette too.
//! The buttons take `Info::theme` through the kit, so the light theme draws them in its colours; no test draws it.

mod card;
mod controls;
pub mod measure;
mod status;
mod toolbar;

pub use card::{CARD_KEYS, FOLDED_LEFT_CARD, FOLDED_RIGHT_CARD, LAYERS_CARD, RIGHT_CARD};
pub use controls::Send;
pub use status::zoom_text;

use card::{card as make_card, folded, header, open_left, open_right};
use controls::toggle;
use measure::{LAYERS_WIDTH, reserved, right_width};
use meldframe_app::{Action, ActivityOp, AppState, Panel, RightTab};
use meldframe_ui_rune::bound::{Colour, Theme, colour, label, label_strong, shared_kit, space};
use meldframe_ui_rune::controls::{Badge, Tab, Tabs};
use rune::{El, col, text};

/// What the host builds and the layout places: the canvas, and the body of each panel. A body is drawn inside its card's
/// scroll area; an empty one is `el()`.
pub struct Parts {
    pub canvas: El,
    pub layers: El,
    pub design: El,
    pub activity: El,
}

impl std::fmt::Debug for Parts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // A Rune element has no `Debug`: the parts are named and not printed.
        f.debug_struct("Parts").finish_non_exhaustive()
    }
}

/// What the layout shows that is not in the app layer's state: the theme, the name of the file, the words of the connection and the
/// count on the Activity tab. The texts are the host's and already safe to show (U9).
#[derive(Debug, Clone, Copy)]
pub struct Info<'a> {
    pub theme: Theme,
    pub file_name: &'a str,
    pub connection: &'a str,
    /// The count to review on the Activity tab: unknown while the app layer has not been told, never none or zero in its place.
    pub activity_badge: Badge,
    /// What the count counts, for a reader who does not see its colour (it follows the number in the tab's name).
    pub activity_badge_label: &'a str,
}

/// The widest the name of the file gets in a folded card: 192 points, the `max-w-48` of the web copy, which is eight
/// times the fifth step of the space scale.
const FOLDED_NAME_WIDTH: f32 = 8.0 * space::S5;

/// The name of the file in a header, one line, cut with an ellipsis. In an open card it takes the room the toggle leaves; a folded
/// card is as wide as its items, and a text that grows would have no width to grow into, so there it is as wide as it is, up to
/// `FOLDED_NAME_WIDTH`.
fn file_name(theme: Theme, name: &str, open: bool) -> El {
    let name = text(name.to_owned())
        .key("file-name")
        .font(if open { label_strong() } else { label() })
        .color(colour(theme, Colour::TextStrong))
        .truncate();
    if open {
        name.grow(1.0)
    } else {
        // The limit is on a box around the text: a card that wraps its items asks the text how wide it would like to be, and
        // the box is what answers with the limit.
        rune::row().max_w(FOLDED_NAME_WIDTH).child(name)
    }
}

/// The two tabs of the right card: the kit's tab list, the one the app layer says is open selected. A press is `SetTab`, and the
/// app layer decides what a tab change does (it drops a question of the Activity panel and asks for the newest batches).
fn tabs<S: 'static>(send: &Send<S>, info: Info<'_>, tab: RightTab) -> El {
    let send = std::rc::Rc::clone(send);
    let activity = Tab::new("activity", "Activity")
        .badge(info.activity_badge)
        .badge_label(info.activity_badge_label);
    Tabs::new(
        "right-tabs",
        "Panel sections",
        vec![Tab::new("design", "Design"), activity],
        if tab == RightTab::Activity {
            "activity"
        } else {
            "design"
        },
    )
    .on_select(move |s: &mut S, id: &str| {
        let tab = if id == "activity" {
            RightTab::Activity
        } else {
            RightTab::Design
        };
        send(
            s,
            Action::Activity {
                op: ActivityOp::SetTab { tab },
            },
        );
    })
    .build(&shared_kit(info.theme))
}

/// The body of a card: the room under the header, scrolling when the panel is taller.
fn body(key: &'static str, content: El) -> El {
    col()
        .key(key)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(Default::default())
        .child(content)
}

/// The editor: the canvas under the open cards, the cards, the tool bar and the status strip, over the window.
pub fn editor<S: 'static>(
    state: &AppState,
    info: Info<'_>,
    parts: Parts,
    send: impl Fn(&mut S, Action) + 'static,
) -> El {
    let send: Send<S> = std::rc::Rc::new(send);
    let theme = info.theme;
    let (layers_open, right_open) = (state.panels.layers, state.panels.properties);
    let room = reserved(layers_open, right_open, state.right_tab);
    let layers_toggle = |on| {
        toggle(
            &send,
            theme,
            "layers-toggle",
            "Layers",
            on,
            Action::TogglePanel {
                panel: Panel::Layers,
            },
        )
    };
    let right_toggle = |on| {
        toggle(
            &send,
            theme,
            "right-toggle",
            "Right panel",
            on,
            Action::TogglePanel {
                panel: Panel::Properties,
            },
        )
    };
    // The canvas keeps the room between the open cards.
    let canvas = col()
        .key("canvas-region")
        .pin(Some(room.left), Some(0.0), Some(room.right), Some(0.0))
        .child(parts.canvas);
    let left = if layers_open {
        let head = header(
            theme,
            "layers-header",
            "layers-header-line",
            vec![file_name(theme, info.file_name, true), layers_toggle(true)],
        );
        open_left(
            make_card(theme, LAYERS_CARD, "Left panel")
                .child(head)
                .child(body("layers-body", parts.layers)),
            LAYERS_WIDTH,
        )
    } else {
        folded(
            make_card(theme, FOLDED_LEFT_CARD, "Left panel"),
            true,
            vec![
                file_name(theme, info.file_name, false),
                layers_toggle(false),
            ],
        )
    };
    let right = if right_open {
        let tab = state.right_tab;
        let head = header(
            theme,
            "right-header",
            "right-header-line",
            vec![right_toggle(true), tabs(&send, info, tab)],
        );
        let panel = match tab {
            RightTab::Design => body("design-body", parts.design),
            RightTab::Activity => body("activity-body", parts.activity),
        };
        open_right(
            make_card(theme, RIGHT_CARD, "Right panel")
                .child(head)
                .child(panel),
            right_width(tab),
        )
    } else {
        folded(
            make_card(theme, FOLDED_RIGHT_CARD, "Right panel"),
            false,
            vec![right_toggle(false)],
        )
    };
    col()
        .key("editor")
        .w_full()
        .h_full()
        .fill(colour(theme, Colour::Canvas))
        // A card that folds, a tab that widens the card and a panel that comes or goes land on the frame the state changed in:
        // there is no spring to wait for, so a tree dump taken after a key is the layout the state asks for.
        .instant_changes()
        .child(canvas)
        .child(left)
        .child(right)
        .child(toolbar::toolbar(theme, state, &send))
        .child(status::status(
            theme,
            state,
            info.connection,
            toolbar::bar_height(),
        ))
}
