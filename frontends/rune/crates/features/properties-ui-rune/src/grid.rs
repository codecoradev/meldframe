//! The tracks of a grid frame, for the Layout section: a list for the columns and one for the rows, each block holding the kind of a track (fixed, fill or hug), its size in px or its share (a hug track has neither) and a button that removes it, and a button after the blocks that adds a fill track up to the limit the app layer gives (`Properties::max_tracks`).
//!
//! The rules are the app layer's: a typed size or share is `Action::Typed` for `TextField::TrackSize` (it parses, holds the range and
//! decides that nothing changes), a kind is `Property::TrackKind` (it gives the track the size its kind takes), and Add and Remove are
//! `Property::AddTrack` and `RemoveTrack`.
//!
//! Tracks have no id of their own, so a block is keyed by its place in the list; a Remove therefore leaves the focus where it was
//! (the next track takes the place of the one removed) and, when the last one was removed, moves it to the Add button, which stays.

use crate::ctx::{Ctx, Opts};
use crate::segmented::segmented;
use crate::words::{TRACK_KINDS, round2};
use meldframe_app_model::{Axis, Property, TextField};
use meldframe_protocol::{Track, TrackKind};
use meldframe_ui_rune::bound::{Colour as C, space};
use meldframe_ui_rune::controls::{Button, IconButton, Size};
use rune::{El, Tx, col, el, row};

/// What one list is called, in its heading, its keys and its labels: `(plural, singular, singular with a capital)`.
fn words(axis: Axis) -> (&'static str, &'static str, &'static str) {
    match axis {
        Axis::Width => ("Columns", "column", "Column"),
        Axis::Height => ("Rows", "row", "Row"),
    }
}

/// The key of the button that adds a track to the list of `axis`.
fn add_key(axis: Axis) -> &'static str {
    match axis {
        Axis::Width => "prop-column-add",
        Axis::Height => "prop-row-add",
    }
}

/// What an empty list of tracks means.
fn empty(axis: Axis) -> &'static str {
    match axis {
        Axis::Width => "Until a column is added the grid has one fill column.",
        Axis::Height => "Until a row is added every row hugs what is in it.",
    }
}

/// The tracks of one axis: the columns are the width axis and the rows the height axis, as in `Property::SetTrack`.
pub(crate) fn tracks<S: 'static>(ctx: &Ctx<S>, axis: Axis) -> El {
    let p = ctx.p;
    let (plural, one, _) = words(axis);
    let list = if axis == Axis::Width {
        &p.columns
    } else {
        &p.rows
    };
    let mut block = col()
        .key(format!("grid-{one}s"))
        .role("group")
        .label(plural)
        .w_full()
        .gap(space::S2)
        .child(
            ctx.label(plural, C::TextMuted)
                .key(format!("{one}s-caption")),
        );
    // A grid with no track written still has what a list of none means (the layout core's rule), so the person is told.
    if list.is_empty() {
        block = block.child(
            ctx.label(empty(axis), C::TextMuted)
                .key(format!("{one}s-hint")),
        );
    }
    for (i, t) in list.iter().enumerate() {
        block = block.child(track(ctx, axis, i, t, list.len()));
    }
    block.child(
        Button::new(add_key(axis), format!("Add {one}"))
            .size(Size::Small)
            .disabled(list.len() >= p.max_tracks)
            .on_press(ctx.act(move || Property::AddTrack { axis }))
            .build(ctx.kit),
    )
}

/// One track: its kind and the button that removes it, and under them its size or its share.
fn track<S: 'static>(ctx: &Ctx<S>, axis: Axis, i: usize, t: &Track, len: usize) -> El {
    let (_, one, cap) = words(axis);
    let n = i + 1;
    let at = TRACK_KINDS.iter().position(|(k, _)| *k == t.kind);
    let kinds = segmented(
        ctx,
        &format!("{one}-{i}-kind"),
        &format!("{} {n} kind", cap),
        &TRACK_KINDS.map(|(_, name)| (name, name)),
        at,
        ctx.choose(at, move |c| Property::TrackKind {
            axis,
            index: i,
            kind: TRACK_KINDS[c].0,
        }),
    );
    let (send, add) = (ctx.sender(), add_key(axis));
    let id = ctx.p.id.clone();
    // The last track has no successor to take its place in the list, so the focus would be lost with it: it goes to the Add button.
    let last = i + 1 == len;
    let remove = IconButton::new("remove", format!("Remove {one} {n}"), ctx.kit.glyph.dash)
        .size(rune_kit::ControlSize::Mini)
        // A grid keeps at least one column (the app layer refuses the removal of the only one as `min_tracks`): the button says so.
        .disabled(axis == Axis::Width && len <= 1)
        .on_press_tx(move |s: &mut S, tx: &mut Tx| {
            if last {
                tx.focus(add, false);
            }
            if let Some(send) = &send {
                send(
                    s,
                    meldframe_app_model::Action::SetProperty {
                        id: id.clone(),
                        property: Property::RemoveTrack { axis, index: i },
                    },
                );
            }
        })
        .build(ctx.kit)
        .key(format!("prop-{one}-{i}-remove"));
    let mut block = col()
        .key(format!("prop-{one}-{i}"))
        .role("group")
        .label(format!("{} {n}", cap))
        .w_full()
        .gap(space::S2)
        .child(
            row()
                .key("track-kind-row")
                .w_full()
                .gap(space::S2)
                .items_center()
                // The group is as wide as its parent (`w_full`), so it goes in a box that takes what the button leaves; set beside the
                // button directly it would take the whole row and push the button out of the card, which clips it.
                .child(el().key("track-kind-box").grow(1.0).min_w(0.0).child(kinds))
                .child(remove),
        );
    // A fixed track has a size in px and a fill track a share; a share nobody wrote is the app layer's one, shown as a hint.
    let (word, hint) = match t.kind {
        TrackKind::Fixed => ("size", None),
        TrackKind::Fill => ("share", Some("1")),
        TrackKind::Hug => return block,
    };
    block = block.child(ctx.typed(
        &format!("{one}-{i}-size"),
        &format!("{} {n} {word}", cap),
        t.size.map(round2).unwrap_or_default(),
        TextField::TrackSize { axis, index: i },
        Opts {
            placeholder: hint,
            ..Opts::default()
        },
    ));
    block
}
