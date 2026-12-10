//! The three menus of the chrome and what they list: the File menu of the Layers header (Files, Export and Make a variant), the New frame
//! menu of the tool bar (the seven presets, each with its size) and the menu of the zoom readout (zoom in, zoom out, 100%, fit all and
//! zoom to selection), in the order of the web copy (`packages/web-shell/src/Layout.svelte`, `presets.ts`, `zoom.ts`).
//!
//! A menu holds no state and no rule (U2). Which one is open is the host's (`Info::menu`, `Hooks::set_menu`), a row runs an entry of
//! the app layer's catalogue by its id (`Hooks::run`, which is the palette's own `run_palette` in the shell, so a row does what the
//! same entry does), and whether a row can be used and the words and keys it shows are read from the entries the host hands over
//! (`Info::entries`, `App::palette`). The menus are `meldframe_ui_rune::controls::Menu`: the surface is mounted in the layer above the
//! page, Escape and a press outside close it, and the focus goes back to the trigger.
//!
//! Not drawn: the File menu entries that need a platform adapter (open, save, download); the app layer has no effect for them.

use crate::controls::Hooks;
use meldframe_app::{FramePreset, PaletteEntry};
use meldframe_ui_rune::controls::{Kit, Menu, MenuItem, Placement};
use rune::El;

/// A menu of the chrome, for the host to say which one is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuId {
    /// The File menu of the Layers header, open or folded.
    File,
    /// The New frame menu of the tool bar.
    NewFrame,
    /// The menu of the zoom readout.
    Zoom,
}

/// The rows of the File menu: the key of the row, which is also the id of the entry it runs, and the words it has when the host
/// handed no entry.
const FILE_ROWS: [(&str, &str); 3] = [
    ("files", "Files"),
    ("export", "Export\u{2026}"),
    ("variant", "Make a variant"),
];

/// The rows of the zoom menu, in the order of the web copy.
const ZOOM_ROWS: [(&str, &str); 5] = [
    ("zoom-in", "Zoom in"),
    ("zoom-out", "Zoom out"),
    ("zoom-reset", "Zoom to 100%"),
    ("zoom-fit", "Fit all"),
    ("zoom-fit-selection", "Zoom to selection"),
];

/// The key of the row of a preset, which is the id of its entry (`preset-<id>`): a literal for each, an exhaustive match, so a
/// preset the app layer adds does not compile until it has a row.
fn preset_key(p: FramePreset) -> &'static str {
    match p {
        FramePreset::Desktop => "preset-desktop",
        FramePreset::DesktopHd => "preset-desktopHd",
        FramePreset::Tablet => "preset-tablet",
        FramePreset::Mobile => "preset-mobile",
        FramePreset::PhoneSmall => "preset-phoneSmall",
        FramePreset::A4 => "preset-a4",
        FramePreset::Letter => "preset-letter",
    }
}

/// The entry of the catalogue with this id.
fn entry<'a>(entries: &'a [PaletteEntry], id: &str) -> Option<&'a PaletteEntry> {
    entries.iter().find(|e| e.id == id)
}

/// A row that runs the entry `id`: the menu closes first, then the entry runs, as the palette closes before it runs.
fn row<S: 'static>(
    hooks: Hooks<S>,
    id: &'static str,
    label: &str,
    shortcut: Option<String>,
    enabled: bool,
) -> MenuItem {
    let item = MenuItem::new(id, label)
        .disabled(!enabled)
        .on_select(move |s: &mut S| {
            (hooks.set_menu)(s, None);
            (hooks.run)(s, id);
        });
    match shortcut {
        Some(shortcut) => item.shortcut(shortcut),
        None => item,
    }
}

/// A menu behind `trigger`: open when the host says it is `id`, closed by Escape and by a press outside it. The surface goes in
/// `layer`.
#[allow(clippy::too_many_arguments)]
fn menu<S: 'static>(
    kit: &Kit,
    hooks: Hooks<S>,
    open: Option<MenuId>,
    id: MenuId,
    key: &'static str,
    label: &'static str,
    trigger: El,
    placement: Placement,
    rows: Vec<MenuItem>,
    layer: &mut Vec<El>,
) -> El {
    let close = hooks.set_menu;
    let menu = rows.into_iter().fold(
        Menu::new(key, label, trigger)
            .open(open == Some(id))
            .placement(placement)
            .on_close(move |s: &mut S| close(s, None)),
        Menu::item,
    );
    menu.build(kit, layer)
}

/// The File menu around `trigger`, opening under it.
pub(crate) fn file<S: 'static>(
    kit: &Kit,
    hooks: Hooks<S>,
    open: Option<MenuId>,
    entries: &[PaletteEntry],
    trigger: El,
    layer: &mut Vec<El>,
) -> El {
    let rows = FILE_ROWS
        .iter()
        .map(|&(id, words)| {
            let e = entry(entries, id);
            row(
                hooks,
                id,
                e.map_or(words, |e| e.label.as_str()),
                e.and_then(|e| e.shortcut.clone()),
                e.is_some_and(|e| e.enabled),
            )
        })
        .collect();
    menu(
        kit,
        hooks,
        open,
        MenuId::File,
        "file-menu-rows",
        "File menu",
        trigger,
        Placement::BottomStart,
        rows,
        layer,
    )
}

/// The New frame menu around `trigger`, opening above it (the bar is at the bottom of the window): a row for each preset, with its
/// size where a shortcut goes, as the web menu does.
pub(crate) fn new_frame<S: 'static>(
    kit: &Kit,
    hooks: Hooks<S>,
    open: Option<MenuId>,
    entries: &[PaletteEntry],
    trigger: El,
    layer: &mut Vec<El>,
) -> El {
    // A row is off where the entry of the same id is (the app layer refuses a new frame while the connection is not live); with no
    // entry handed over it is on, and the app layer decides.
    let rows = FramePreset::ALL
        .iter()
        .map(|&p| {
            let (w, h) = p.size();
            let key = preset_key(p);
            row(
                hooks,
                key,
                p.name(),
                Some(format!("{w} \u{d7} {h}")),
                entry(entries, key).is_none_or(|e| e.enabled),
            )
        })
        .collect();
    menu(
        kit,
        hooks,
        open,
        MenuId::NewFrame,
        "frame-presets-rows",
        "New frame",
        trigger,
        Placement::Top,
        rows,
        layer,
    )
}

/// The menu of the zoom readout around `trigger`, opening above it and ending at its end edge.
pub(crate) fn zoom<S: 'static>(
    kit: &Kit,
    hooks: Hooks<S>,
    open: Option<MenuId>,
    entries: &[PaletteEntry],
    trigger: El,
    layer: &mut Vec<El>,
) -> El {
    let rows = ZOOM_ROWS
        .iter()
        .map(|&(id, words)| {
            let e = entry(entries, id);
            row(
                hooks,
                id,
                e.map_or(words, |e| e.label.as_str()),
                e.and_then(|e| e.shortcut.clone()),
                e.is_none_or(|e| e.enabled),
            )
        })
        .collect();
    menu(
        kit,
        hooks,
        open,
        MenuId::Zoom,
        "zoom-rows",
        "Zoom",
        trigger,
        Placement::TopEnd,
        rows,
        layer,
    )
}
