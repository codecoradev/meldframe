//! The Import variables dialog: the field for the CSS text, the file chooser, the help, the result of the last import and its report, and
//! Close and Import.
//!
//! Whether it is open, what the last import came to (the status, the counts, the report) and the name of the file the text came from are the
//! app layer's (`VariablesIo`); the text of the field and the note about the file are the view's ([`PanelUi`]). Import sends the text as it is
//! (`ImportVariables`: the app layer reads it, refuses it or makes the commands as one undo step), and a text that changes puts away the
//! result it was not made from (`ClearVariablesImport`).

use crate::import_words::{
    ImportWords, ResultTone, entry_rows, import_help, import_words, omitted_text,
};
use crate::ui::{Host, Out, PanelUi};
use crate::view::View;
use meldframe_app_model::{Action, ImportEntry, ImportEntryKind};
use meldframe_ui_rune::bound::{self, Colour as C, HAIRLINE, Theme, colour, radius, size, space};
use meldframe_ui_rune::controls::{Button, Dialog, Kit, TextArea, Variant};
use rune::{El, ScrollSpec, col, el, row, text};

/// The most the report's list is high before it scrolls, in points (the web's `max-h-48`).
const REPORT_HEIGHT: f32 = 192.0;

/// The Import variables dialog, in `layer` while the app layer says it is open.
pub fn import_dialog<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    ui: &PanelUi,
    v: View,
    layer: &mut Vec<El>,
) {
    let theme = if kit.dark { Theme::Dark } else { Theme::Light };
    let close = host.send.clone();
    let max =
        v.io.import
            .as_ref()
            .map_or(v.limits.import_variables, |r| r.max_variables);
    let mut body = col()
        .key("import")
        .w_full()
        .gap(space::S3)
        .padding(space::S4)
        .child(field(kit, host, ui))
        .child(file_row(kit, host, ui, &v, theme));
    for (i, line) in import_help(max).into_iter().enumerate() {
        body = body.child(
            text(line)
                .key(format!("import-help@{i}"))
                .font(bound::caption())
                .color(colour(theme, C::TextMuted))
                .wrap()
                .w_full(),
        );
    }
    body = body.child(result(theme, &v)).child(footer(kit, host, ui));
    Dialog::new("import-dialog", "Import variables")
        .description("Add the variables of CSS text to this file. Your file changes only when you press Import, and one undo takes the import back.")
        .width(size::ACTIVITY * 2.0)
        .child(body)
        .open(v.io.import_open)
        .on_close(move |s: &mut S| close(s, Out::Action(Action::CloseVariablesImport {})))
        .build(kit, layer);
}

/// The field: the text is the host's edit, and a change of it puts away what the app layer holds about the text it replaced.
fn field<S: 'static>(kit: &Kit, host: &Host<S>, ui: &PanelUi) -> El {
    let (access, send) = (host.ui.clone(), host.send.clone());
    let edit = &ui.import.edit;
    TextArea::new("import-text", "CSS to import", edit)
        .rows(10)
        .placeholder("Paste CSS with a :root, .dark or @theme block")
        .on_edit({
            let access = access.clone();
            move |s: &mut S| &mut access(s).import.edit
        })
        .on_change(move |s: &mut S, _| {
            if let Some(a) = access(s).import.typed() {
                send(s, Out::Action(a));
            }
        })
        .build(kit)
}

/// Choose a file, Clear and the note about the file.
fn file_row<S: 'static>(kit: &Kit, host: &Host<S>, ui: &PanelUi, v: &View, theme: Theme) -> El {
    let (access, send) = (host.ui.clone(), host.send.clone());
    let (choose, access_choose) = (host.send.clone(), host.ui.clone());
    let empty = ui.import.text().is_empty();
    let mut line = row()
        .w_full()
        .gap(space::S3)
        .center_y()
        .child(
            Button::new("import-choose", "Choose a file\u{2026}")
                .on_press(move |s: &mut S| {
                    let ticket = access_choose(s).import.begin_choose();
                    choose(s, Out::ChooseImportFile(ticket));
                })
                .build(kit),
        )
        .child(
            Button::new("import-clear", "Clear")
                .disabled(empty)
                .on_press(move |s: &mut S| {
                    if let Some(a) = access(s).import.clear() {
                        send(s, Out::Action(a));
                    }
                })
                .build(kit),
        );
    // A status region that is always on the page, so the note is announced when it is put in.
    let mut note = row().key("import-note").role("status").grow(1.0).min_w(0.0);
    if let Some(n) = ui.import.note(v.io.import_source.as_deref()) {
        note = note.child(
            text(n.text)
                .key("text")
                .font(bound::label())
                .color(colour(theme, if n.ok { C::TextMuted } else { C::Danger }))
                .truncate(),
        );
    }
    line = line.child(note);
    line
}

fn footer<S: 'static>(kit: &Kit, host: &Host<S>, ui: &PanelUi) -> El {
    let (close, access, send) = (host.send.clone(), host.ui.clone(), host.send.clone());
    let blank = ui.import.text().trim().is_empty();
    row()
        .w_full()
        .gap(space::S2)
        .justify_end()
        .child(
            Button::new("import-close", "Close")
                .on_press(move |s: &mut S| close(s, Out::Action(Action::CloseVariablesImport {})))
                .build(kit),
        )
        .child(
            Button::new("import-run", "Import")
                .variant(Variant::Primary)
                .disabled(blank)
                .on_press(move |s: &mut S| {
                    let text = access(s).import.text();
                    send(s, Out::Action(Action::ImportVariables { text }));
                })
                .build(kit),
        )
}

/// The result of the last import and its report, in one status region that is always on the page.
fn result(theme: Theme, v: &View) -> El {
    let c = |role| colour(theme, role);
    let mut region = col()
        .key("import-result")
        .role("status")
        .w_full()
        .gap(space::S3);
    if let Some(r) = v.io.import.as_ref() {
        let words = import_words(r, &v.manage.limits);
        region = region.child(summary(theme, &words));
        if let Some(rep) = r.report.as_ref().filter(|p| !p.entries.is_empty()) {
            region = region.child(report(theme, &rep.entries));
            if let Some(more) = omitted_text(rep.omitted) {
                region = region.child(
                    text(more)
                        .key("import-omitted")
                        .font(bound::caption())
                        .color(c(C::TextMuted))
                        .wrap()
                        .w_full(),
                );
            }
        }
    }
    region
}

fn summary(theme: Theme, w: &ImportWords) -> El {
    let c = |role| colour(theme, role);
    let (fill, ink) = match w.tone {
        ResultTone::Ok => (C::Field, C::TextStrong),
        ResultTone::Neutral => (C::Field, C::Text),
        ResultTone::Error => (C::DangerBg, C::DangerText),
    };
    let mut title = row().gap(space::S2).center_y();
    if w.tone == ResultTone::Ok {
        title = title.child(
            el().key("dot")
                .w(space::S2)
                .h(space::S2)
                .radius(radius::PILL)
                .fill(c(C::Success))
                .a11y_hidden(),
        );
    }
    title = title.child(
        text(w.title)
            .key("import-title")
            .font(bound::label_strong())
            .color(c(ink)),
    );
    let mut out = col()
        .key("import-summary")
        .w_full()
        .gap(space::S1)
        .px(space::S3)
        .py(space::S2)
        .radius(radius::MD)
        .fill(c(fill))
        .child(title);
    for (i, line) in w.lines.iter().enumerate() {
        out = out.child(
            text(line.clone())
                .key(format!("import-line@{i}"))
                .font(bound::label())
                .color(c(ink))
                .wrap()
                .w_full(),
        );
    }
    out
}

/// The report: a bordered list with its count, a badge for the kind of each line, the name it is about and what it says.
fn report(theme: Theme, entries: &[ImportEntry]) -> El {
    let c = |role| colour(theme, role);
    let count = entries.len();
    let header = row()
        .w_full()
        .h(size::CONTROL_LG)
        .px(space::S3)
        .gap(space::S2)
        .center_y()
        .fill(c(C::Field))
        .child(
            text("Report")
                .font(bound::text_style(
                    bound::font_size::SMALL,
                    bound::font_weight::SEMIBOLD,
                ))
                .color(c(C::TextStrong)),
        )
        .child(
            el().px(space::S2)
                .radius(radius::PILL)
                .border(HAIRLINE, c(C::Border))
                // The count is part of the region's name, so it stays out of the tree on its own.
                .a11y_hidden()
                .child(
                    text(count.to_string())
                        .key("count")
                        .font(bound::caption())
                        .color(c(C::TextStrong)),
                ),
        );
    let mut rows = col()
        .w_full()
        .max_h(REPORT_HEIGHT)
        .scroll(ScrollSpec::default());
    for row_ in entry_rows(entries) {
        let e = row_.entry;
        let (word, fill, ink) = match e.kind {
            ImportEntryKind::Converted => ("converted", C::WarningBg, C::Warning),
            ImportEntryKind::Skipped => ("skipped", C::Field, C::TextMuted),
            ImportEntryKind::Note => ("note", C::Field, C::TextSecondary),
        };
        rows = rows.child(
            row()
                .key(format!("import-entry@{}", row_.identity))
                .w_full()
                .px(space::S3)
                .py(space::S2)
                .gap(space::S3)
                .border(HAIRLINE, c(C::Hairline))
                .child(
                    el().w(80.0)
                        .px(space::S2)
                        .radius(radius::PILL)
                        .fill(c(fill))
                        .center()
                        .child(text(word).key("kind").font(bound::caption()).color(c(ink))),
                )
                .child(
                    text(e.name.clone())
                        .key("name")
                        .font(bound::mono())
                        .color(c(C::TextStrong))
                        .truncate()
                        .w(144.0),
                )
                .child(
                    text(e.message.clone())
                        .key("message")
                        .font(bound::label())
                        .color(c(C::TextSecondary))
                        .wrap()
                        .grow(1.0)
                        .min_w(0.0),
                ),
        );
    }
    col()
        .key("import-report")
        .role("region")
        .label(format!("Import report: {count}"))
        .w_full()
        .radius(radius::MD)
        .border(HAIRLINE, c(C::Border))
        .child(header)
        .child(rows)
}
