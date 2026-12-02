//! The mode switch of each collection that has more than one mode, with the hint that says what it is for.

use crate::keys;
use crate::look::note_font;
use crate::ui::{Host, Out};
use crate::words::MODE_HINT;
use meldframe_app_model::{Action, VariablesPanel};
use meldframe_ui_rune::bound::{self, Colour as C, space};
use meldframe_ui_rune::controls::{Kit, Segment, Segmented};
use meldframe_ui_rune::words::name_of;
use rune::{El, col, text};

/// The mode switch of each collection that has more than one mode, with the hint that says what it is for.
pub(crate) fn switches<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    p: &VariablesPanel,
    ink: &dyn Fn(C) -> rune::Color,
) -> Vec<El> {
    let mut out = Vec::new();
    for c in p.collections.iter().filter(|c| c.modes.len() > 1) {
        let name = name_of(&c.name).to_owned();
        let options = c
            .modes
            .iter()
            .map(|m| Segment::new(m.id.clone(), name_of(&m.name)))
            .collect();
        let (send, collection) = (host.send.clone(), c.id.clone());
        // A collection holds up to 16 modes with names of up to 256 characters, so the switch wraps and cuts a long name.
        let switch = Segmented::new("modes", format!("Mode of {name}"), options, Some(&c.active))
            .wrapping()
            .on_select(move |s: &mut S, mode: &str| {
                send(
                    s,
                    Out::Action(Action::SetMode {
                        collection: collection.clone(),
                        mode: Some(mode.to_owned()),
                    }),
                );
            })
            .build(kit)
            .key(keys::collection("var-modes", &c.id));
        out.push(
            col()
                .key(keys::collection("var-modes-group", &c.id))
                .w_full()
                .gap(space::S1)
                .child(
                    text(name)
                        .key("name")
                        .font(bound::caption())
                        .color(ink(C::TextMuted))
                        .truncate(),
                )
                .child(switch),
        );
    }
    if !out.is_empty() {
        out.push(
            text(MODE_HINT)
                .key("var-mode-hint")
                .font(note_font())
                .color(ink(C::TextMuted))
                .wrap()
                .w_full(),
        );
    }
    out
}
