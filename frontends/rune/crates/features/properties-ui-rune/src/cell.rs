//! The Cell section of a child of a grid frame: the column and the row it sits at, how many columns and rows it spans, and a button that clears the cell so that the child is auto again and takes the next free cell (the app layer says when the section is there, `Properties::parent_grid`).
//!
//! A number typed in a field is `Action::Typed` for `TextField::Cell`: the app layer parses it (a whole number from 1), puts the other
//! coordinate at 1 when only one was typed (the column and the row come together) and decides that nothing changes. Nothing here
//! says what an empty cell holds: a number nobody wrote is shown as a hint.

use crate::ctx::{Ctx, Opts};
use crate::section::{pair, section};
use meldframe_app_model::{Action, CellPart, Property, TextField};
use meldframe_ui_rune::controls::{Button, Size};
use rune::{El, Tx};

pub(crate) fn cell<S: 'static>(ctx: &Ctx<S>) -> El {
    let p = ctx.p;
    let c = p.cell;
    let text = |n: Option<u32>| n.map(|n| n.to_string()).unwrap_or_default();
    let field = |key: &str, label: &str, n: Option<u32>, part: CellPart, hint: &'static str| {
        ctx.typed(
            key,
            label,
            text(n),
            TextField::Cell { part },
            Opts {
                placeholder: Some(hint),
                ..Opts::default()
            },
        )
    };
    let place = pair(
        "cell-place",
        vec![
            field(
                "cell-col",
                "Cell column",
                c.and_then(|c| c.col),
                CellPart::Col {},
                "Auto",
            ),
            field(
                "cell-row",
                "Cell row",
                c.and_then(|c| c.row),
                CellPart::Row {},
                "Auto",
            ),
        ],
    );
    let spans = pair(
        "cell-spans",
        vec![
            field(
                "cell-colspan",
                "Column span",
                c.map(|c| c.col_span),
                CellPart::ColSpan {},
                "1",
            ),
            field(
                "cell-rowspan",
                "Row span",
                c.map(|c| c.row_span),
                CellPart::RowSpan {},
                "1",
            ),
        ],
    );
    let mut body = vec![place, spans];
    if c.is_some() {
        let (send, id) = (ctx.sender(), p.id.clone());
        body.push(
            Button::new("prop-cell-clear", "Clear cell")
                .size(Size::Small)
                .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                    // The button goes away with the cell, so the focus moves first, to the column field, which stays.
                    tx.focus("prop-cell-col", false);
                    if let Some(send) = &send {
                        send(
                            s,
                            Action::SetProperty {
                                id: id.clone(),
                                property: Property::SetCell {
                                    col: None,
                                    row: None,
                                    col_span: 1,
                                    row_span: 1,
                                },
                            },
                        );
                    }
                })
                .build(ctx.kit),
        );
    }
    section(ctx, "section-cell", "Cell", body)
}
