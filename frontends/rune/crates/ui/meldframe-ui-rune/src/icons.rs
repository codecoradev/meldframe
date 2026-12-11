//! The glyphs of the editor's chrome: the tools, undo and redo, the New frame plus, the menu, help and the theme switch, as Rune icons.
//!
//! Each is drawn on a 16 point grid with the `icon` stroke of the token table (1.5 points, round), repeating the path data of the web
//! icon set (`packages/web-chrome/src/icons.ts`, which stays until E8.6). They are Rune [`Icon`]s, so an
//! [`IconButton`](crate::controls::IconButton) draws them in its ink, and the kit's own glyphs (check, close, chevrons) stay the kit's.
//! `tests/icons.rs` holds that the stroke is the `icon` token.

use rune::Icon;

/// One stroked path in the ink of the control, round caps and joins, the `icon` stroke width of the table (1.5).
macro_rules! path {
    ($d:expr) => {
        concat!(
            r#"<path d=""#,
            $d,
            r#"" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
        )
    };
}

macro_rules! icon {
    ($name:ident, $key:literal, $body:expr) => {
        pub static $name: Icon = Icon {
            name: concat!("meldframe-", $key),
            view: 16.0,
            body: $body,
        };
    };
}

icon!(SELECT, "select", path!("M3.5 2.5l9 4.5-4 1.3L7 12.5z"));
icon!(
    FRAME,
    "frame",
    path!("M6 2.5v11M10 2.5v11M2.5 6h11M2.5 10h11")
);
icon!(
    RECTANGLE,
    "rectangle",
    concat!(
        r#"<rect x="2.5" y="3.5" width="11" height="9" rx="1.5" "#,
        r#"stroke="currentColor" stroke-width="1.5" fill="none"/>"#
    )
);
icon!(
    ELLIPSE,
    "ellipse",
    concat!(
        r#"<circle cx="8" cy="8" r="5.5" "#,
        r#"stroke="currentColor" stroke-width="1.5" fill="none"/>"#
    )
);
icon!(TEXT, "text", path!("M3 4V3h10v1M8 3v10M6 13h4"));
icon!(PLUS, "plus", path!("M8 3v10M3 8h10"));
icon!(MENU, "menu", path!("M3 4.5h10M3 8h10M3 11.5h10"));
icon!(UNDO, "undo", path!("M6 3L3 6l3 3M3 6h6a4 4 0 0 1 0 8H6"));
icon!(REDO, "redo", path!("M10 3l3 3-3 3M13 6H7a4 4 0 0 0 0 8h3"));
icon!(
    HELP,
    "help",
    concat!(
        r#"<circle cx="8" cy="8" r="6" stroke="currentColor" stroke-width="1.5" fill="none"/>"#,
        path!("M6.3 6.2a1.8 1.8 0 1 1 3 1.2C8.5 8 8 8.3 8 9.2M8 11.4v.1")
    )
);
icon!(
    PANEL_LEFT,
    "panel-left",
    concat!(
        r#"<rect x="3" y="3" width="10" height="10" rx="1.5" "#,
        r#"stroke="currentColor" stroke-width="1.5" fill="none"/>"#,
        path!("M6 3v10")
    )
);
icon!(
    PANEL_RIGHT,
    "panel-right",
    concat!(
        r#"<rect x="3" y="3" width="10" height="10" rx="1.5" "#,
        r#"stroke="currentColor" stroke-width="1.5" fill="none"/>"#,
        path!("M10 3v10")
    )
);
// A disc with its right half filled: the web icon set has no theme glyph, so this one is drawn here, in its grid and stroke.
icon!(
    THEME,
    "theme",
    concat!(
        r#"<circle cx="8" cy="8" r="5.5" stroke="currentColor" stroke-width="1.5" fill="none"/>"#,
        r#"<path d="M8 2.5a5.5 5.5 0 0 1 0 11z" fill="currentColor"/>"#
    )
);

/// Every glyph of this set, for a test that walks them.
pub static ALL: [&Icon; 13] = [
    &SELECT,
    &FRAME,
    &RECTANGLE,
    &ELLIPSE,
    &TEXT,
    &PLUS,
    &MENU,
    &UNDO,
    &REDO,
    &HELP,
    &THEME,
    &PANEL_LEFT,
    &PANEL_RIGHT,
];
