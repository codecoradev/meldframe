//! The list of the panel: each collection with its variables, a heading above the first of each type, and the lines that say how much of
//! it is drawn.

use crate::keys;
use crate::look::note_font;
use crate::panel::View;
use crate::row::variable_row;
use crate::ui::{Host, PanelUi};
use crate::words::{more_line, truncated_line, type_label};
use meldframe_protocol::VarType;
use meldframe_ui_rune::bound::{self, Colour as C, size, space};
use meldframe_ui_rune::controls::Kit;
use meldframe_ui_rune::words::name_of;
use rune::{El, ScrollSpec, col, row, text};

/// The list: each collection with its variables, a heading above the first of each type.
pub(crate) fn list<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    ui: &PanelUi,
    view: View,
    ink: &dyn Fn(C) -> rune::Color,
) -> El {
    let p = view.panel;
    let note = |words: String, key: String| {
        text(words)
            .key(key)
            .font(note_font())
            .color(ink(C::TextMuted))
            .wrap()
            .w_full()
    };
    let mut list = col()
        .key("var-list")
        .w_full()
        .max_h(size::VARIABLES_LIST)
        .scroll(ScrollSpec::default());
    for c in &p.collections {
        let mut section = col()
            .key(keys::collection("collection", &c.id))
            .role("group")
            .label(name_of(&c.name))
            .w_full()
            .gap(space::S1);
        if p.collections.len() > 1 {
            section = section.child(
                text(name_of(&c.name))
                    .key("title")
                    .role("heading")
                    .font(bound::label_strong())
                    .color(ink(C::TextStrong))
                    .truncate()
                    .pt(space::S2),
            );
        }
        for v in &c.variables {
            if let Some(h) = v.heading {
                let kind = match h.kind {
                    VarType::Color => "color",
                    VarType::Number => "number",
                };
                section = section.child(
                    row()
                        .key(keys::heading(&c.id, kind))
                        .role("heading")
                        .label(format!("{} {}", type_label(h.kind), h.count))
                        .gap(space::S1)
                        .px(space::S1)
                        .pt(space::S2)
                        .child(
                            text(type_label(h.kind))
                                .key("type")
                                .font(bound::text_style(
                                    bound::font_size::SMALL,
                                    bound::font_weight::REGULAR,
                                ))
                                .color(ink(C::TextMuted))
                                .a11y_hidden(),
                        )
                        .child(
                            text(h.count.to_string())
                                .key("count")
                                .font(note_font())
                                .color(ink(C::TextMuted))
                                .a11y_hidden(),
                        ),
                );
            }
            section = section.child(variable_row(kit, host, ui, c, v, view.target));
        }
        if let Some(more) = more_line(c) {
            section = section.child(note(more, keys::collection("var-more", &c.id)));
        }
        list = list.child(section);
    }
    list
}

/// The line under the list when the search matched more variables than the panel lists.
pub(crate) fn truncated(
    p: &meldframe_app_model::VariablesPanel,
    ink: &dyn Fn(C) -> rune::Color,
) -> Option<El> {
    truncated_line(p).map(|words| {
        text(words)
            .key("var-truncated")
            .font(note_font())
            .color(ink(C::TextMuted))
            .wrap()
            .w_full()
    })
}
