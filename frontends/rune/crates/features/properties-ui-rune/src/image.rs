//! The image picker of the Fill section and the row of the image a fill has.
//!
//! Whether the picker is open, its list, its cursor to the next page and whether it is loading or failed are the app layer's
//! (`AppState::assets`); only the tile the keyboard cursor is on is the panel's (`PanelUi`). An asset has no name yet, so a tile says the
//! first 8 characters of its id, its type and its size. The images themselves are not fetched here: a tile draws a block that says the
//! type, where the web draws the thumbnail.

use crate::ctx::Ctx;
use crate::segmented::segmented;
use meldframe_app_model::{Action, AssetInfo, AssetsState, FillKind};
use meldframe_protocol::ImageFit;
use meldframe_ui_rune::bound::{
    Colour as C, HAIRLINE, font_size, font_weight, radius, size, space, text_style,
};
use meldframe_ui_rune::controls::{Button, IconButton, Size};
use rune::{El, Key, KeyEvent, Orientation, ScrollSpec, Tx, col, el, row, text};

/// Tiles to a row.
const COLUMNS: usize = 3;

pub(crate) const IMAGE_FITS: [(ImageFit, &str); 3] = [
    (ImageFit::Cover, "Cover"),
    (ImageFit::Contain, "Contain"),
    (ImageFit::Fill, "Fill"),
];

/// The first 8 characters of an asset id: what a tile and the current image show in place of a name.
pub(crate) fn short_id(id: &str) -> String {
    id.chars().take(8).collect()
}

fn type_text(mime: &str) -> &str {
    match mime {
        "image/png" => "PNG",
        "image/jpeg" => "JPEG",
        "image/webp" => "WebP",
        "image/gif" => "GIF",
        other => other,
    }
}

/// A size for a person: bytes, then KB and MB (1,024 to the step) with one decimal for MB. A size that rounds to 1,024 KB is 1.0 MB.
fn size_text(bytes: u64) -> String {
    const KB: u64 = 1024;
    let kb = (bytes as f64 / KB as f64).round();
    if bytes < KB {
        format!("{bytes} B")
    } else if kb < KB as f64 {
        format!("{kb} KB")
    } else {
        format!(
            "{:.1} MB",
            (bytes as f64 / (KB * KB) as f64 * 10.0).round() / 10.0
        )
    }
}

/// The name of a tile: what it shows, then the type and the size.
fn tile_label(a: &AssetInfo) -> String {
    format!(
        "Image {}, {}, {}",
        short_id(&a.id),
        type_text(&a.mime),
        size_text(a.bytes)
    )
}

/// Where an arrow key takes the cursor of a grid of `count` tiles in `columns`: a row up or down. `None` for any other key, an empty grid,
/// and while Alt, Ctrl or Meta is held, so the shortcuts of the system are left alone. (Left, Right, Home and End are the focus group's.)
fn row_move(
    key: &Key,
    index: usize,
    count: usize,
    columns: usize,
    modified: bool,
) -> Option<usize> {
    if count == 0 || modified {
        return None;
    }
    match key {
        Key::Down => Some((index + columns).min(count - 1)),
        Key::Up => Some(index.saturating_sub(columns)),
        _ => None,
    }
}

/// The picker, open while the app state says it is open for this node.
pub(crate) fn picker<S: 'static>(ctx: &Ctx<S>, assets: &AssetsState) -> El {
    let send = |a: Action| {
        let send = ctx.sender();
        move |s: &mut S, _: &mut Tx| {
            if let Some(send) = &send {
                send(s, a.clone());
            }
        }
    };
    let current = ctx.p.image.as_ref().map(|i| i.asset_id.as_str());
    let close = {
        let (send, kind) = (ctx.sender(), ctx.p.fill_kind);
        move |s: &mut S, tx: &mut Tx| {
            if let Some(send) = &send {
                send(s, Action::CloseAssets {});
            }
            // The picker is gone: the focus goes back to the type that is chosen, not to the page.
            tx.focus(format!("prop-fill-type-{}", kind_key(kind)), true);
        }
    };
    let mut body = col()
        .key("image-picker")
        .role("group")
        .label("Choose an image")
        .w_full()
        .gap(space::S2)
        .padding(space::S2)
        .radius(radius::MD)
        .fill(ctx.c(C::SurfaceRaised))
        .border(HAIRLINE, ctx.c(C::Border))
        .on_key({
            let close = close.clone();
            move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                let escape = ev.key == Key::Escape;
                if escape {
                    close(s, tx);
                }
                escape
            }
        });
    let title = text("Choose an image")
        .key("title")
        .role("heading")
        .font(text_style(font_size::SMALL, font_weight::SEMIBOLD))
        .color(ctx.c(C::TextStrong))
        .grow(1.0);
    let x = IconButton::new("close", "Close image picker", ctx.kit.glyph.close)
        .size(rune_kit::ControlSize::Mini)
        .on_press_tx(close.clone())
        .build(ctx.kit)
        .key("image-picker-close");
    body = body.child(
        row()
            .key("image-picker-head")
            .w_full()
            .gap(space::S2)
            .items_center()
            .child(title)
            .child(x),
    );
    if let Some(code) = &assets.error {
        body = body.child(
            col()
                .key("image-picker-error")
                .role("alert")
                .label(format!("Images could not be loaded ({code})."))
                .w_full()
                .gap(space::S2)
                .child(ctx.label(
                    format!("Images could not be loaded ({code})."),
                    C::DangerText,
                ))
                .child(
                    Button::new("image-picker-retry", "Try again")
                        .size(Size::Small)
                        .on_press_tx(send(Action::RetryAssets {}))
                        .build(ctx.kit),
                ),
        );
    } else if assets.loading && !assets.loaded && assets.items.is_empty() {
        body = body.child(
            ctx.label("Loading images\u{2026}", C::TextMuted)
                .key("image-picker-loading")
                .role("status"),
        );
    } else if assets.loaded && assets.items.is_empty() {
        body = body.child(
            ctx.label(
                "No images in this workspace yet. An agent can upload one.",
                C::TextMuted,
            )
            .key("image-picker-empty"),
        );
    }
    if !assets.items.is_empty() {
        body = body.child(grid(ctx, assets, current));
    }
    if assets.capped {
        body = body.child(
            ctx.label(
                format!(
                    "The first {} images are listed; there are more in this workspace.",
                    assets.items.len()
                ),
                C::TextMuted,
            )
            .key("image-picker-capped")
            .role("status"),
        );
    }
    if assets.next.is_some() {
        body = body.child(
            Button::new(
                "image-picker-more",
                if assets.loading {
                    "Loading\u{2026}"
                } else {
                    "Load more"
                },
            )
            .size(Size::Small)
            .on_press_tx(send(Action::LoadMoreAssets {}))
            .build(ctx.kit),
        );
    }
    body
}

fn kind_key(kind: FillKind) -> &'static str {
    match kind {
        FillKind::Solid => "solid",
        FillKind::None => "none",
        FillKind::Linear => "linear",
        FillKind::Radial => "radial",
        FillKind::Image => "image",
    }
}

/// The tiles: one Tab stop (the tile under the cursor), the arrows, Home and End of the focus group, and a row up or down on Up and Down.
fn grid<S: 'static>(ctx: &Ctx<S>, assets: &AssetsState, current: Option<&str>) -> El {
    let count = assets.items.len();
    let cursor = ctx.tile_cursor().min(count.saturating_sub(1));
    let mut list = el()
        .key("image-tiles")
        .role("group")
        .label("Images in this workspace")
        .w_full()
        .equal_columns(COLUMNS)
        .gap(space::S2)
        // A page is up to 200 tiles: the grid is 8 control heights tall at most and scrolls, as the web's does, and a key that moves
        // the focus takes the tile into view.
        .max_h(size::CONTROL_LG * 8.0)
        .scroll(ScrollSpec::default())
        .focus_group()
        .orientation(Orientation::Horizontal);
    for (i, a) in assets.items.iter().enumerate() {
        let on = current == Some(a.id.as_str());
        let (send, id, asset) = (ctx.sender(), ctx.p.id.clone(), a.id.clone());
        let kind_after = FillKind::Image;
        let tile = col()
            .key(format!("image-tile-{i}"))
            .role("button")
            .label(tile_label(a))
            .focusable(true)
            .focus_selected(i == cursor)
            .focus_ring(
                meldframe_ui_rune::bound::stroke::FOCUS,
                meldframe_ui_rune::bound::stroke::FOCUS_OFFSET,
                ctx.c(C::Selection),
            )
            .w_full()
            .gap(space::S1)
            .padding(space::S1)
            .radius(radius::SM)
            .border(HAIRLINE, ctx.c(if on { C::Accent } else { C::Border }))
            .fill(ctx.c(if on { C::ChipBg } else { C::Surface }))
            .child(
                el().key("preview")
                    .w_full()
                    .h(size::CONTROL_XL)
                    .radius(radius::SM)
                    .fill(ctx.c(C::Field))
                    .center()
                    .a11y_hidden()
                    .child(
                        text(type_text(&a.mime).to_owned())
                            .font(text_style(font_size::CAPTION, font_weight::REGULAR))
                            .color(ctx.c(C::TextMuted)),
                    ),
            )
            .child(
                text(short_id(&a.id))
                    .key("id")
                    .font(text_style(font_size::CAPTION, font_weight::REGULAR))
                    .color(ctx.c(C::TextMuted))
                    .truncate()
                    .a11y_hidden(),
            )
            .press_on_return()
            .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                if let Some(send) = &send {
                    send(
                        s,
                        Action::SetImageFill {
                            id: id.clone(),
                            asset_id: asset.clone(),
                            fit: None,
                        },
                    );
                }
                tx.focus(format!("prop-fill-type-{}", kind_key(kind_after)), true);
            })
            .on_key(move |_: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                let modified = ev.mods.alt || ev.mods.ctrl || ev.mods.cmd || ev.mods.logo;
                let Some(to) = row_move(&ev.key, i, count, COLUMNS, modified) else {
                    return false;
                };
                // `Tx::focus` does not scroll: the tile is taken into view in the grid, and in no other viewport.
                tx.focus(format!("image-tile-{to}"), true);
                tx.scroll_into_view_in("image-tiles", format!("image-tile-{to}"));
                true
            })
            .on_focus_change(ctx.focus_cursor(i));
        list = list.child(tile);
    }
    list
}

/// The image the fill has: its block and short id, a button that opens the picker again, and the fit.
pub(crate) fn current<S: 'static>(ctx: &Ctx<S>) -> Vec<El> {
    let Some(image) = &ctx.p.image else {
        return Vec::new();
    };
    let (send, id, asset, fit) = (
        ctx.sender(),
        ctx.p.id.clone(),
        image.asset_id.clone(),
        image.fit,
    );
    let open = {
        let (send, id) = (send.clone(), id.clone());
        move |s: &mut S, tx: &mut Tx| {
            if let Some(send) = &send {
                send(s, Action::OpenAssets { id: id.clone() });
            }
            tx.focus_when_shown("image-tile-0", true);
        }
    };
    let thumb = el()
        .key("prop-fill-image-thumb")
        .w(size::CONTROL_LG)
        .h(size::CONTROL_LG)
        .radius(radius::SM)
        .fill(ctx.c(C::Field))
        .border(HAIRLINE, ctx.c(C::Border))
        .a11y_hidden();
    let line = row()
        .key("prop-fill-image")
        .role("group")
        .label(format!("Image {}", short_id(&image.asset_id)))
        .w_full()
        .gap(space::S2)
        .items_center()
        .child(thumb)
        .child(
            text(format!("Image {}", short_id(&image.asset_id)))
                .key("id")
                .font(text_style(font_size::SMALL, font_weight::REGULAR))
                .color(ctx.c(C::Text))
                .truncate()
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden(),
        )
        .child(
            Button::new("prop-fill-image-change", "Change image")
                .size(Size::Small)
                .on_press_tx(open)
                .build(ctx.kit),
        );
    let at = IMAGE_FITS.iter().position(|(f, _)| *f == fit);
    let options = IMAGE_FITS.map(|(_, name)| (name, name));
    let fits = segmented(
        ctx,
        "fill-image-fit",
        "Image fit",
        &options,
        at,
        move |s: &mut S, i: usize, _: &mut Tx| {
            if Some(i) != at
                && let Some(send) = &send
            {
                send(
                    s,
                    Action::SetImageFill {
                        id: id.clone(),
                        asset_id: asset.clone(),
                        fit: Some(IMAGE_FITS[i].0),
                    },
                );
            }
        },
    );
    vec![line, fits]
}
