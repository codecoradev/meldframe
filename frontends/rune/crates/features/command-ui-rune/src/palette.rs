//! The command palette: a modal card near the top of the window with a search field and the list of entries it narrows, opened by
//! Control or Command and K.
//!
//! The entries are the app layer's (`App::palette` for the query the shell passes, in the order and with the shortcuts it gives), and
//! so are the rules of the keys: `meldframe_app::palette::on_key` says what the arrows and Enter do and `highlight_at` which row is
//! highlighted. The view keeps no query and no choice of its own (U2): the text is a `TextEdit` of the shell's state, the row the
//! pointer chose is `picked`, and the card reports what the person did through the [`Handlers`] of the shell.
//!
//! It is a combobox in the pattern of the ARIA guide, as the web copy is: the focus stays in the search field, the highlighted row
//! is named as the field's active descendant, a row that cannot run now is listed, dimmed and never highlighted. The card is a modal
//! of Rune's stack (the page under it is inert, Tab stays in it, Escape and a press on the scrim close it), so the focus goes to
//! the field when it opens and back to the control that had it when it closes, by the rules of `tests/focus.rs` of
//! `meldframe-ui-rune`. Control or Command and K is not read here: the field leaves it to the window, which asks the app layer.
//!
//! Where the web copy differs: the results line ("N results", N being the number of entries listed for the query, so it depends on
//! the data) is drawn under the list and not only read by a screen reader, and the shortcut chip is the sheet's.

use crate::rows::{list, row_key};
use meldframe_app::palette::{Entry, KeyResult, highlight_at, on_key, results_text};
use meldframe_ui_rune::bound::{self, Colour as C, HAIRLINE, colour, radius, size, space};
use meldframe_ui_rune::controls::Kit;
use rune::{AutoComplete, El, Key, KeyEvent, LiveRegion, TextEdit, Tx, col, el, text};
use std::rc::Rc;

/// What the shell does when the person acts on the palette.
pub struct Handlers<S> {
    /// Where the query text lives in the shell's state: Rune writes the keystrokes there.
    pub edit: fn(&mut S) -> &mut TextEdit,
    /// The text changed: the choice of the pointer is forgotten and the list is made again.
    pub typed: fn(&mut S),
    /// The highlight moved to this entry (an arrow key, or the pointer over a row).
    pub pick: fn(&mut S, &str),
    /// This entry runs (Enter on the highlighted row, or a press on a row that can run).
    pub run: fn(&mut S, &str),
    /// Escape or a press on the scrim.
    pub close: fn(&mut S),
}

impl<S> std::fmt::Debug for Handlers<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Handlers").finish_non_exhaustive()
    }
}

impl<S> Clone for Handlers<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Handlers<S> {}

/// The palette over `entries`, the ones the app layer lists for the query in `edit`.
#[derive(Debug)]
pub struct Palette<'a> {
    entries: &'a [Entry],
    edit: &'a TextEdit,
    picked: Option<&'a str>,
}

impl<'a> Palette<'a> {
    /// `picked` is the id of the row the pointer chose, if it is still listed.
    pub fn new(entries: &'a [Entry], edit: &'a TextEdit, picked: Option<&'a str>) -> Palette<'a> {
        Palette {
            entries,
            edit,
            picked,
        }
    }

    /// The card goes in `layer` with a scrim under it.
    pub fn build<S: 'static>(self, k: &Kit, layer: &mut Vec<El>, h: Handlers<S>) {
        let theme = if k.dark {
            bound::Theme::Dark
        } else {
            bound::Theme::Light
        };
        let c = |role| colour(theme, role);
        let at = highlight_at(self.entries, self.picked);
        let current = at.map(|i| row_key(&self.entries[i].id));
        let field = field(self.edit, self.entries, at, current, k, h);
        let rule = el().h(HAIRLINE).w_full().fill(c(C::Hairline));
        let body = if self.entries.is_empty() {
            text("Nothing matches.")
                .key("palette-empty")
                .font(bound::text_style(
                    bound::font_size::SMALL,
                    bound::font_weight::REGULAR,
                ))
                .color(c(C::TextMuted))
                .padding(space::S4)
        } else {
            list(self.entries, at, &c, h)
        };
        let status = text(results_text(self.entries.len()))
            .key("palette-status")
            .font(bound::text_style(
                bound::font_size::CAPTION,
                bound::font_weight::REGULAR,
            ))
            .color(c(C::TextMuted))
            .px(space::S4)
            .pb(space::S2)
            .live_region(LiveRegion::Polite);
        let panel = col()
            .key("palette")
            .role("dialog")
            .label("Command palette")
            .description("Type to narrow the list. The up and down arrows choose, Enter runs, Escape closes.")
            .w_full()
            .max_w(2.0 * size::INSPECTOR)
            .shrink()
            .min_h(0.0)
            .radius(radius::LG)
            .clip_rounded(radius::LG)
            .fill(c(C::SurfaceRaised))
            .border(HAIRLINE, c(C::MenuBorder))
            .child(field)
            .child(rule)
            .child(body)
            .child(status)
            .modal(true, h.close);
        let panel = k.elevate(panel, &k.elevation.md);
        layer.push(
            el().key("palette-scrim")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(k.c.scrim)
                .a11y_hidden(),
        );
        layer.push(
            col()
                .key("palette-layer")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .padding(space::S4)
                .pt(3.0 * space::S6)
                .items_center()
                .child(panel),
        );
    }
}

/// The search field: plain, in the body size, naming the highlighted row as its active descendant. Arrow keys and Enter are the
/// app layer's (`on_key`); every other key is the field's.
fn field<S: 'static>(
    edit: &TextEdit,
    entries: &[Entry],
    at: Option<usize>,
    current: Option<String>,
    k: &Kit,
    h: Handlers<S>,
) -> El {
    let theme = if k.dark {
        bound::Theme::Dark
    } else {
        bound::Theme::Light
    };
    let mut kit = k.clone();
    kit.c.text_base = colour(theme, C::Text);
    kit.c.text_faint = colour(theme, C::TextMuted);
    let listed: Rc<[Entry]> = entries.into();
    rune_kit::TextInput::new(edit)
        .label("Search commands")
        .placeholder("Search commands\u{2026}")
        .plain()
        .width(None)
        .height(size::CONTROL_WIDE)
        .text_style(bound::text_style(
            bound::font_size::BODY,
            bound::font_weight::REGULAR,
        ))
        .auto_complete(AutoComplete::List)
        .active_descendant(current)
        .on_edit(h.edit)
        .on_change(move |s: &mut S, _: &mut Tx| (h.typed)(s))
        .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            let Some(name) = key_name(&ev.key) else {
                return false;
            };
            match on_key(name, at, &listed) {
                Some(KeyResult::Move(to)) => {
                    (h.pick)(s, &listed[to].id);
                    tx.scroll_into_view_in("palette-list", row_key(&listed[to].id));
                    true
                }
                Some(KeyResult::Run(to)) => {
                    (h.run)(s, &listed[to].id);
                    true
                }
                None => false,
            }
        })
        .build(&kit)
        .key("palette-input")
        .px(space::S2)
}

/// The name the app layer's `on_key` knows a key by: the arrows and Enter.
fn key_name(key: &Key) -> Option<&'static str> {
    match key {
        Key::Up => Some("ArrowUp"),
        Key::Down => Some("ArrowDown"),
        Key::Enter => Some("Enter"),
        _ => None,
    }
}
