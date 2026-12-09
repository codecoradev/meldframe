//! The pieces every declaration builder shares: one declaration, the styles of a node, and the values that may be bound.

use crate::names::{hex_alpha, hex_colour, px};
use crate::report::Report;
use meldframe_layout::{Rect, TextMeasurer};
use meldframe_protocol::Bind;
use std::collections::HashMap;

/// One CSS declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Decl {
    pub prop: &'static str,
    pub value: String,
}

/// The declarations of a node: on the element, and on its `::after` (the border).
#[derive(Debug, Default)]
pub(crate) struct Style {
    pub main: Vec<Decl>,
    pub after: Vec<Decl>,
    /// A text whose box the measurer decides: a hug width (`min-width` is pinned from it) or a hug height (the
    /// wrapped height). A fill height is set by the layout (flex or stretch) and is not counted. `line-height` comes
    /// from the measurer for every text, so this is not all of them.
    pub measured: bool,
}

/// The place a core gave a child in its grid: column, row, and the two spans.
pub(crate) type Spot = (usize, usize, usize, usize);

/// What the styles of one export read.
pub(crate) struct Cx<'a> {
    pub names: &'a HashMap<String, String>,
    pub rects: &'a HashMap<String, Rect>,
    pub measurer: &'a dyn TextMeasurer,
    pub asset_base: &'a str,
    /// The spot of every flow child of every grid frame of the export, from the core (`grid_spots`).
    pub spots: &'a HashMap<String, Spot>,
}

pub(crate) fn d(prop: &'static str, value: impl Into<String>) -> Decl {
    Decl {
        prop,
        value: value.into(),
    }
}

/// The four sides as one CSS value (`a`, or `t r b l`); `None` when all are zero.
pub(crate) fn sides(t: f64, r: f64, b: f64, l: f64) -> Option<String> {
    if (t, r, b, l) == (0.0, 0.0, 0.0, 0.0) {
        None
    } else if t == r && r == b && b == l {
        Some(px(t))
    } else {
        Some(format!("{} {} {} {}", px(t), px(r), px(b), px(l)))
    }
}

/// The color of a bound or literal fill: `var(--x)` when the variable is in the export, else what was painted.
pub(crate) fn colour(
    cx: &Cx,
    bind: &Bind<String>,
    painted: Option<(u32, f64)>,
    id: &str,
    rep: &mut Report,
) -> Option<String> {
    if let Bind::Var(r) = bind {
        if let Some(name) = cx.names.get(&r.var) {
            return Some(format!("var({name})"));
        }
        rep.warn(
            "unresolved_binding",
            Some(id),
            format!(
                "fill is bound to {}, which does not resolve; exported as the default fill",
                r.var
            ),
        );
    }
    painted.map(|(rgb, alpha)| hex_alpha(rgb, alpha))
}

/// A number that is a length: `calc(var(--x) * 1px)` when bound, else the painted value in px.
pub(crate) fn length(
    cx: &Cx,
    bind: &Bind<f64>,
    painted: f64,
    field: &str,
    id: &str,
    rep: &mut Report,
) -> String {
    if let Bind::Var(r) = bind {
        if let Some(name) = cx.names.get(&r.var) {
            return format!("calc(var({name}) * 1px)");
        }
        rep.warn(
            "unresolved_binding",
            Some(id),
            format!(
                "{field} is bound to {}, which does not resolve; exported as the default",
                r.var
            ),
        );
    }
    px(painted)
}

/// A colour field that a stylesheet may carry: the hex text as it is, else `transparent` and an `invalid_colour`
/// finding (the text is never copied: a stylesheet takes hex colours only).
pub(crate) fn safe_colour(text: &str, field: &str, id: &str, rep: &mut Report) -> String {
    match hex_colour(text) {
        Some(c) => c.to_owned(),
        None => {
            rep.unsupported(
                "invalid_colour",
                id,
                &format!("{field} is not a hex colour; exported as transparent"),
            );
            "transparent".into()
        }
    }
}
