//! The panel: the search, the buttons of the dialogs, the mode switches, and the variables of each collection listed by type.

use crate::field::{Wire, text_field};
use crate::keys::SEARCH;
use crate::look::note_font;
use crate::ui::{Host, Out, PanelUi};
use crate::view::View;
use crate::words::{count_line, empty_line};
use meldframe_app_model::{Action, ManageOp, VariablesPanel};
use meldframe_ui_rune::bound::{self, Colour as C, Theme, colour, space};
use meldframe_ui_rune::controls::{Button, Kit, Size};
use rune::{El, col, el, row, text};
use std::rc::Rc;

/// A small button that sends `action`.
fn button<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    key: &'static str,
    label: &'static str,
    action: Action,
) -> El {
    let send = host.send.clone();
    Button::new(key, label)
        .size(Size::Small)
        .on_press(move |s: &mut S| send(s, Out::Action(action.clone())))
        .build(kit)
}

/// The Export variables button: disabled when the host has no dialog to show for it.
fn export_button<S: 'static>(kit: &Kit, host: &Host<S>) -> El {
    let send = host.send.clone();
    Button::new("var-export", "Export variables")
        .size(Size::Small)
        .disabled(!host.export)
        .on_press(move |s: &mut S| send(s, Out::Action(Action::OpenVariablesExport {})))
        .build(kit)
}

/// The search field.
fn search<S: 'static>(kit: &Kit, host: &Host<S>, ui: &PanelUi, p: &VariablesPanel) -> El {
    let change: Rc<dyn Fn(String) -> Action> = Rc::new(|query| Action::SetVariablesQuery { query });
    text_field(
        kit,
        host,
        ui,
        (SEARCH, "var-search".to_owned()),
        "Search variables",
        p.query.clone(),
        Wire {
            change: Some(change),
            commit: None,
            placeholder: "Search variables",
            error: None,
        },
    )
}

/// The panel. The three dialogs its buttons open (the manage view, Import variables and Export variables) are the app layer's state
/// (`manage.open`, `variables_io`), and the editor draws them in the layer above the page, so that they stay when this panel goes.
pub fn variables_panel<S: 'static>(kit: &Kit, host: &Host<S>, ui: &PanelUi, view: View) -> El {
    let theme = if kit.dark { Theme::Dark } else { Theme::Light };
    let ink = move |role| colour(theme, role);
    let p = view.panel;
    let small = bound::text_style(bound::font_size::SMALL, bound::font_weight::REGULAR);
    let mut out = col()
        .key("variables")
        .role("group")
        .label("Variables")
        .w_full()
        .gap(space::S2)
        .child(search(kit, host, ui, p))
        .child(
            row()
                .key("var-header")
                .w_full()
                .gap(space::S2)
                .items_center()
                .child(button(
                    kit,
                    host,
                    "var-manage",
                    "Manage",
                    Action::Manage {
                        op: ManageOp::Open {},
                    },
                ))
                .child(el().grow(1.0))
                .child(
                    text(count_line(p))
                        .key("var-count")
                        .font(note_font())
                        .color(ink(C::TextMuted)),
                ),
        )
        .child(
            row()
                .key("var-dialogs")
                .w_full()
                .gap(space::S2)
                .flex_wrap()
                .child(button(
                    kit,
                    host,
                    "var-import",
                    "Import variables",
                    Action::OpenVariablesImport {},
                ))
                .child(export_button(kit, host)),
        );
    for m in crate::modes::switches(kit, host, p, &ink) {
        out = out.child(m);
    }
    out = out.child(crate::list::list(kit, host, ui, view, &ink));
    if let Some(words) = crate::list::truncated(p, &ink) {
        out = out.child(words);
    }
    if let Some(words) = empty_line(p) {
        out = out.child(
            text(words)
                .key("var-empty")
                .font(small)
                .color(ink(C::TextMuted))
                .wrap()
                .w_full(),
        );
    }
    out
}
