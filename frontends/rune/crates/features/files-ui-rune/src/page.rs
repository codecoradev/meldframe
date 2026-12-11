//! The page: the title and Create file, the status region, then the list (or the words for a list that is loading, failed or empty) and
//! Load more.
//!
//! Which state the list is in, whether a further page waits, the refusal and the note that the open file is gone are the app layer's
//! (`AppState::files`). The status region is always in the tree and the line is put into it, because a region that appears together with
//! its text is not announced.

use crate::row::file_row;
use crate::ui::{Out, Props, Send};
use crate::{keys, words};
use meldframe_app::FilesOp;
use meldframe_ui_rune::bound::{
    self, Colour, Theme, colour, font_size, font_weight, radius, size, space,
};
use meldframe_ui_rune::controls::{Button, Kit, Size, Variant};
use rune::{El, ScrollSpec, TextEdit, col, row, text};
use std::rc::Rc;

/// The widest the content gets: two of the Activity's cards side by side.
const WIDTH: f32 = size::ACTIVITY * 2.0;

/// A line of words: one style for the text of the page, breaking anywhere.
fn line(theme: Theme, key: &str, words: impl Into<String>, role: Colour) -> El {
    text(words.into())
        .key(key.to_owned())
        .font(bound::label())
        .color(colour(theme, role))
        .wrap_anywhere()
}

/// A button of the page that sends `op`.
fn press<S: 'static>(
    k: &Kit,
    send: &Send<S>,
    key: &'static str,
    label: &str,
    variant: Variant,
    enabled: bool,
    op: FilesOp,
) -> El {
    let send = Rc::clone(send);
    Button::new(key, label)
        .size(Size::Small)
        .variant(variant)
        .disabled(!enabled)
        .on_press(move |s: &mut S| send(s, Out::Op(op.clone())))
        .build(k)
}

/// The status region: the note that the file the editor had open is gone, and the line the last refusal says with a button that takes it
/// away.
fn status<S: 'static>(props: Props<'_>, k: &Kit, send: &Send<S>) -> El {
    let (theme, files) = (props.theme, props.files);
    let mut region = col()
        .key(keys::STATUS)
        .role("status")
        .w_full()
        .gap(space::S2);
    if let Some(gone) = files.gone {
        region = region.child(
            row()
                .key(keys::GONE)
                .w_full()
                .px(space::S3)
                .py(space::S2)
                .radius(radius::MD)
                .fill(colour(theme, Colour::WarningBg))
                .child(
                    line(
                        theme,
                        "files-gone-text",
                        words::gone_words(gone),
                        Colour::Warning,
                    )
                    .grow(1.0)
                    .min_w(0.0),
                ),
        );
    }
    if let Some(code) = &files.refusal {
        region = region.child(
            row()
                .key(keys::REFUSAL)
                .w_full()
                .gap(space::S3)
                .center_y()
                .px(space::S3)
                .py(space::S2)
                .radius(radius::MD)
                .fill(colour(theme, Colour::DangerBg))
                .child(
                    line(
                        theme,
                        "files-refusal-text",
                        meldframe_ui_rune::words::words_for(words::WORDS, code, words::GENERAL),
                        Colour::DangerText,
                    )
                    .grow(1.0)
                    .min_w(0.0),
                )
                .child(press(
                    k,
                    send,
                    keys::DISMISS,
                    "Dismiss",
                    Variant::Ghost,
                    true,
                    FilesOp::Dismiss {},
                )),
        );
    }
    region
}

/// What stands in the place of the rows while there are none to show: the first read, a read that failed and a workspace with no file.
fn instead<S: 'static>(props: Props<'_>, k: &Kit, send: &Send<S>) -> Option<El> {
    let (theme, files) = (props.theme, props.files);
    if !files.rows.is_empty() {
        return None;
    }
    if files.loading && !files.loaded {
        return Some(line(theme, keys::LOADING, words::LOADING, Colour::TextMuted).role("status"));
    }
    if let Some(code) = &files.error {
        let mut failed = col().key("files-failed-box").gap(space::S3).child(
            line(
                theme,
                keys::FAILED,
                words::failed_words(code),
                Colour::DangerText,
            )
            .role("alert"),
        );
        if code != "unauthenticated" {
            failed = failed.child(press(
                k,
                send,
                keys::TRY_AGAIN,
                "Try again",
                Variant::Primary,
                !files.loading,
                FilesOp::Refresh {},
            ));
        }
        return Some(failed);
    }
    if files.loaded {
        return Some(
            col()
                .key("files-empty-box")
                .gap(space::S3)
                .child(line(theme, keys::EMPTY, words::EMPTY, Colour::TextMuted))
                .child(press(
                    k,
                    send,
                    keys::EMPTY_CREATE,
                    "Create file",
                    Variant::Primary,
                    !files.creating,
                    FilesOp::Create { title: None },
                )),
        );
    }
    None
}

/// The page of the file list.
pub fn files_page<S: 'static>(
    props: Props<'_>,
    send: impl Fn(&mut S, Out) + 'static,
    access: fn(&mut S) -> &mut TextEdit,
) -> El {
    let send: Send<S> = Rc::new(send);
    let (theme, files) = (props.theme, props.files);
    let k = bound::shared_kit(theme);
    let header = row()
        .key("files-header")
        .w_full()
        .gap(space::S3)
        .center_y()
        .justify_between()
        .child(
            text(words::HEADING)
                .key(keys::TITLE)
                .role("heading")
                .level(1)
                .font(bound::text_style(font_size::HEADING, font_weight::SEMIBOLD))
                .color(colour(theme, Colour::TextStrong)),
        )
        .child(
            row()
                .key("files-actions")
                .gap(space::S2)
                .child(press(
                    &k,
                    &send,
                    keys::REFRESH,
                    "Refresh",
                    Variant::Secondary,
                    !files.loading,
                    FilesOp::Refresh {},
                ))
                .child(press(
                    &k,
                    &send,
                    keys::CREATE,
                    "Create file",
                    Variant::Primary,
                    !files.creating,
                    FilesOp::Create { title: None },
                )),
        );
    let mut list = col()
        .key(keys::LIST)
        .role("list")
        .label("Files")
        .w_full()
        .gap(space::S2);
    for r in &files.rows {
        list = list.child(file_row(props, &k, &send, r, access));
    }
    if files.more {
        list = list.child(press(
            &k,
            &send,
            keys::MORE,
            if files.loading_more {
                "Loading\u{2026}"
            } else {
                "Load more"
            },
            Variant::Secondary,
            !files.loading_more,
            FilesOp::LoadMore {},
        ));
    }
    let mut content = col()
        .key("files-content")
        .w_full()
        .max_w(WIDTH)
        .h_full()
        .gap(space::S4)
        .padding(space::S5)
        .child(header)
        .child(status(props, &k, &send));
    if let Some(words) = instead(props, &k, &send) {
        content = content.child(words);
    }
    if !files.rows.is_empty() {
        // The rows scroll in their own box, and the title and the status stay where they are.
        content = content.child(
            col()
                .key("files-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(list),
        );
    }
    col()
        .key(keys::PAGE)
        .role("main")
        .label("Files")
        .w_full()
        .h_full()
        .items_center()
        .fill(colour(theme, Colour::Canvas))
        .child(content)
}
