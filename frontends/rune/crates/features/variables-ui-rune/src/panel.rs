//! The panel: the search, the buttons of the dialogs, the mode switches, and the variables of each collection listed by type.

use crate::field::{Wire, text_field};
use crate::keys;
use crate::look::note_font;
use crate::manage_form::draft_key;
use crate::ui::{Host, Out, PanelUi, SEARCH};
use crate::words::{count_line, display, empty_line, shown_value};
use meldframe_app_model::{Action, AppState, ManageOp, ManageState, VariablesPanel};
use meldframe_ui_rune::bound::{self, Colour as C, Theme, colour, space};
use meldframe_ui_rune::controls::{Button, Kit, Size};
use rune::{El, col, el, row, text};
use std::rc::Rc;

/// What the panel draws from the app layer.
#[derive(Debug, Clone, Copy)]
pub struct View<'a> {
    /// The panel the app layer built: empty while the panel is closed.
    pub panel: &'a VariablesPanel,
    /// The manage view: whether it is open, the collection it shows and its forms.
    pub manage: &'a ManageState,
    /// The one selected node, which the bind buttons act on; none for no selection or several.
    pub target: Option<&'a str>,
}

impl<'a> View<'a> {
    pub fn of(state: &'a AppState) -> View<'a> {
        View {
            panel: &state.variables,
            manage: &state.manage,
            target: match state.selection.as_slice() {
                [id] => Some(id),
                _ => None,
            },
        }
    }
}

/// The fields of the panel as the app layer shows them: the search, and the value of each listed variable in the mode its collection is on.
pub(crate) fn fields(state: &AppState) -> Vec<(String, String)> {
    let drafts = &state.manage.drafts;
    let mut out = vec![
        (SEARCH.to_owned(), state.variables.query.clone()),
        (draft_key("collection"), drafts.collection.text.clone()),
        (draft_key("mode"), drafts.mode.text.clone()),
        (draft_key("variable"), drafts.variable.text.clone()),
    ];
    for c in &state.variables.collections {
        for v in &c.variables {
            if let Some(val) = shown_value(c, &v.values) {
                out.push((keys::value(&v.id, &val.mode), display(val)));
            }
        }
    }
    out
}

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
                .child(button(
                    kit,
                    host,
                    "var-export",
                    "Export variables",
                    Action::OpenVariablesExport {},
                )),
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
