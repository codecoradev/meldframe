//! The overlays of the shell: the command palette and the shortcut sheet, drawn over the window by `command-ui-rune` from the app
//! layer's data and opened and closed by the app layer (`AppState::overlay`, `Action::Overlay`).
//!
//! The shell holds only the view state of the palette that the app layer has no place for: the text of the search field (a `TextEdit`
//! that Rune edits) and the row the pointer chose. Both are forgotten whenever the overlay changes, so a palette opens empty. The text
//! is never sent to the app layer: the entries for it are `App::palette(query, mac)`, a function of it.

use crate::State;
use command_ui_rune::{Handlers, Palette, Sheet};
use meldframe_app::keys::sheet::sheet;
use meldframe_app::{Action, Effect, Event, Overlay, OverlayOp, PaletteRan};
use meldframe_camera::visible_world_rect;
use meldframe_ui_rune::controls::Kit;
use rune::{El, TextEdit};

/// What the palette shows beyond the app layer's entries.
#[derive(Debug, Default)]
pub(crate) struct PaletteView {
    pub(crate) query: TextEdit,
    pub(crate) picked: Option<String>,
}

const HANDLERS: Handlers<State> = Handlers {
    edit: |s| &mut s.palette.query,
    typed: |s| s.palette.picked = None,
    pick: |s, id| s.palette.picked = Some(id.to_owned()),
    run: State::run_palette,
    close: |s| s.close(Overlay::Palette),
};

/// The card of the open overlay goes in `layer`, nothing when none is open.
pub(crate) fn build(state: &State, k: &Kit, layer: &mut Vec<El>) {
    match state.app.state().overlay {
        Some(Overlay::Palette) => {
            let shown = state.app.palette(&state.palette.query.text, state.mac);
            Palette::new(
                &shown,
                &state.palette.query,
                state.palette.picked.as_deref(),
            )
            .build(k, layer, HANDLERS);
        }
        Some(Overlay::Help) => {
            let groups = sheet(state.mac, state.app.layout_on_canvas());
            Sheet::new(&groups).build(k, layer, |s: &mut State| s.close(Overlay::Help));
        }
        None => {}
    }
}

impl State {
    /// Close `overlay` if it is the one that is open.
    fn close(&mut self, overlay: Overlay) {
        self.act(Action::Overlay {
            op: OverlayOp::Close { overlay },
        });
    }

    /// Run the entry `id` of the palette, as a person does with Enter or a press on its row. A new frame is centred on the middle of
    /// what the canvas shows; the app layer closes the palette first and refuses an entry that cannot run.
    pub fn run_palette(&mut self, id: &str) {
        let s = self.app.state();
        let view = visible_world_rect(&s.camera, s.viewport);
        let centre = (view.x + view.w / 2.0, view.y + view.h / 2.0);
        let before = s.overlay;
        if let PaletteRan::Done(effects) = self.app.run_palette(id, centre) {
            self.settle(effects, before);
        }
    }

    /// What follows an action or an entry of the palette: the events are taken, the drafts of the text edit and of the fields of the
    /// Properties and Variables panels are brought in step with the app layer (a value another actor or an undo changed shows in its
    /// field, a refused text is put back) and the Activity panel's status line hears the events, the effects go to the transport (or
    /// wait in the outbox of a state with none), and the view state of the palette is forgotten when the overlay changed. The events it
    /// took are returned.
    pub(crate) fn settle(&mut self, effects: Vec<Effect>, before: Option<Overlay>) -> Vec<Event> {
        let events = self.app.take_events();
        self.text.sync(self.app.state());
        self.panels.saw(self.app.state(), &events);
        self.toast_saw(&events);
        self.signed_out_saw(&events);
        if !self.batching {
            self.panels.sync(self.app.state());
        }
        self.route(effects);
        if self.app.state().overlay != before {
            self.palette = PaletteView::default();
        }
        events
    }
}
