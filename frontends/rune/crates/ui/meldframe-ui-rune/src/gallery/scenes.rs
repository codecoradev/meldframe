//! What each scene draws: the control of the scene on the canvas colour, a step of space in, and the overlays it leaves in a layer
//! above the page.

use super::{Gallery, Kind, Six};
use crate::bound::{self, Colour, colour, size, space};
use crate::controls::{
    self, Badge, Button, Dialog, Field, IconButton, Menu, MenuItem, Popover, Segment, Segmented,
    State, Switch, Tab, Tabs, TextArea, Variant, tooltip,
};
use rune::{Cx, El, col, el, row};

/// The tabs a scene draws, `selected` first. The last one is disabled in every scene.
const TABS: [(&str, &str); 4] = [
    ("design", "Design"),
    ("activity", "Activity"),
    ("review", "Review"),
    ("archive", "Archive"),
];

pub(super) fn press(key: &'static str) -> impl Fn(&mut Gallery) + 'static {
    move |g: &mut Gallery| g.log.push(format!("press:{key}"))
}

fn field(
    g: &Gallery,
    key: &'static str,
    label: &'static str,
    error: Option<&'static str>,
) -> Field {
    let f = Field::new(key, label, g.value.clone(), &g.edit)
        .state(g.forced())
        .on_edit(|g: &mut Gallery| &mut g.edit)
        .on_commit(|g: &mut Gallery, _| {
            g.log.push(format!("commit:{}", g.edit.text));
            if !g.refuse {
                g.value = g.edit.text.clone();
            }
        })
        .on_cancel(|g: &mut Gallery, _| g.log.push("cancel".into()));
    match error {
        Some(e) => f.error(e),
        None => f,
    }
}

/// A multi-line field of four lines: the page's own edit, and what the field reported (`change:<text>`).
fn textarea(g: &Gallery) -> TextArea {
    TextArea::new("subject", "CSS to import", &g.edit)
        .rows(4)
        .placeholder("Paste CSS with a :root block")
        .state(g.forced())
        .on_edit(|g: &mut Gallery| &mut g.edit)
        .on_change(|g: &mut Gallery, _| g.log.push(format!("change:{}", g.edit.text)))
}

fn switch(key: &'static str, on: bool, state: State) -> Switch {
    Switch::new(key, "Clip content", on)
        .state(state)
        .on_toggle(|g: &mut Gallery| {
            g.on = !g.on;
            g.log.push("toggle".into());
        })
}

/// The tabs of a scene: the forced state is the second tab's (`Activity`, with a count), and in the `Selected` scene it is the
/// selected tab.
fn tabs(g: &Gallery, k: &rune_kit::Kit) -> El {
    let state = g.forced();
    let tabs = TABS
        .iter()
        .map(|&(id, label)| {
            let tab = Tab::new(id, label);
            match id {
                "activity" => tab
                    .badge(Badge::Count(3))
                    .badge_label("unread")
                    .state(state),
                "review" => tab.badge(Badge::Unknown).badge_label("pending"),
                "archive" => tab.disabled(true),
                // A count of zero draws nothing and adds nothing to the name.
                "design" => tab.badge(Badge::Count(0)).badge_label("open"),
                _ => tab,
            }
        })
        .collect();
    let selected = if g.six == Six::Selected {
        "activity"
    } else {
        &g.tab
    };
    Tabs::new("subject", "Right panel", tabs, selected)
        .on_select(|g: &mut Gallery, id: &str| {
            g.tab = id.to_owned();
            g.log.push(format!("select:{id}"));
        })
        .build(k)
}

/// Five scales, `1x` chosen. The forced state is the `2x` segment's, which in the `Selected` scene is the chosen one, and the last
/// segment is disabled in every scene.
fn segmented(g: &Gallery, k: &rune_kit::Kit) -> El {
    let chosen = if g.six == Six::Selected {
        "2"
    } else {
        &g.segment
    };
    let segments = [
        ("0.5", "0.5x"),
        ("1", "1x"),
        ("2", "2x"),
        ("3", "3x"),
        ("4", "4x"),
    ]
    .into_iter()
    .map(|(id, shown)| {
        let s = Segment::new(id, shown);
        match id {
            "2" => s.state(g.forced()),
            "4" => s.disabled(true),
            _ => s,
        }
    })
    .collect();
    Segmented::new("scale", "PNG scale", segments, Some(chosen))
        .on_select(|g: &mut Gallery, id: &str| {
            g.segment = id.to_owned();
            g.log.push(format!("segment:{id}"));
        })
        .build(k)
}

/// Two icon buttons, the first with a shortcut; in the scenes that show the tooltip it is open on the first. The hint is a
/// literal, not an accelerator: the kit formats an accelerator's keycaps per platform (⌘ on macOS, Ctrl elsewhere), which the
/// golden would bake in and the other platforms' runs would fail; a literal shows as given on every platform, which is what
/// the golden of a look asks for (the accelerator path has its own tests in the kit).
fn tooltips(g: &Gallery, k: &rune_kit::Kit, layer: &mut Vec<El>) -> El {
    let first = IconButton::new("first", "Search layers", k.glyph.search)
        .shortcut("⌘K")
        .state(if g.six == Six::Focus {
            State::Focus
        } else {
            State::Rest
        })
        .disabled(g.six == Six::Disabled)
        .on_press(press("first"))
        .build(k);
    let first = if matches!(g.six, Six::Hover | Six::Focus) {
        tooltip::open(k, "tip", first, "Search layers", Some("⌘K"), layer)
    } else {
        first
    };
    let second = IconButton::new("second", "Panels", k.glyph.close)
        .on_press(press("second"))
        .build(k);
    row().gap(space::S2).child(first).child(second)
}

/// A menu behind an icon button; open, with the forced state on its second row.
fn menu(g: &Gallery, k: &rune_kit::Kit, layer: &mut Vec<El>) -> El {
    let state = g.forced();
    let trigger = IconButton::new("menu-button", "File menu", k.glyph.chevron_down)
        .on_press(|g: &mut Gallery| g.menu_open = !g.menu_open)
        .build(k);
    let item = |id: &'static str, label: &'static str| {
        MenuItem::new(id, label).on_select(move |g: &mut Gallery| {
            g.menu_open = false;
            g.log.push(format!("select:{id}"));
        })
    };
    Menu::new("file", "File menu", trigger)
        .item(item("rename", "Rename").shortcut("⌘R"))
        .item(item("duplicate", "Duplicate").state(state))
        .item(item("export", "Export").disabled(true))
        .item(item("delete", "Delete"))
        .open(g.menu_open)
        .on_close(|g: &mut Gallery| {
            g.menu_open = false;
            g.log.push("close".into());
        })
        .build(k, layer)
}

/// A popover behind a button; open, with the forced state on the button in its body.
fn popover(g: &Gallery, k: &rune_kit::Kit, layer: &mut Vec<El>) -> El {
    let trigger = Button::new("share-button", "Share")
        .on_press(|g: &mut Gallery| g.popover_open = !g.popover_open)
        .build(k);
    let copy = Button::new("copy", "Copy link")
        .variant(Variant::Primary)
        .state(g.forced())
        .on_press(press("copy"))
        .build(k);
    Popover::new("share", trigger)
        .title("Share link")
        .description("Anyone with the link can view the file.")
        .child(copy)
        .open(g.popover_open)
        .on_close(|g: &mut Gallery| {
            g.popover_open = false;
            g.log.push("close".into());
        })
        .build(k, layer)
}

/// The confirmation dialog, open, over the button that opened it; the forced state is the Delete button's.
fn dialog(g: &Gallery, k: &rune_kit::Kit, layer: &mut Vec<El>) -> El {
    confirm(g, k, layer, g.forced());
    Button::new("opener", "Delete file...")
        .on_press(|g: &mut Gallery| g.dialog = Some("confirm"))
        .build(k)
}

/// The confirm dialog of the scenes (`dialog` is `Some("confirm")` while it is open).
fn confirm(g: &Gallery, k: &rune_kit::Kit, layer: &mut Vec<El>, state: State) {
    let cancel = Button::new("cancel", "Cancel")
        .on_press(|g: &mut Gallery| {
            g.dialog = None;
            g.log.push("cancel".into());
        })
        .build(k);
    let delete = Button::new("delete", "Delete")
        .variant(Variant::Destructive)
        .state(state)
        .on_press(|g: &mut Gallery| {
            g.dialog = None;
            g.log.push("delete".into());
        })
        .build(k);
    Dialog::new("confirm", "Delete file?")
        .description("It is removed from the workspace.")
        .child(
            row()
                .gap(space::S2)
                .padding(space::S4)
                .child(cancel)
                .child(delete),
        )
        .open(g.dialog == Some("confirm"))
        .on_close(|g: &mut Gallery| {
            g.dialog = None;
            g.log.push("close:confirm".into());
        })
        .build(k, layer);
}

/// The scene of the focus rules: a menu whose row opens the confirm dialog, a button that opens an export dialog, a palette whose
/// entry opens the confirm dialog, and a button that opens nothing (the page under a dialog).
fn handoff(g: &Gallery, k: &rune_kit::Kit, layer: &mut Vec<El>) -> El {
    let open = |id: &'static str| move |g: &mut Gallery| g.dialog = Some(id);
    let trigger = IconButton::new("menu-button", "File menu", k.glyph.chevron_down)
        .on_press(|g: &mut Gallery| g.menu_open = !g.menu_open)
        .build(k);
    let menu = Menu::new("file", "File menu", trigger)
        .item(MenuItem::new("rename", "Rename").on_select(|g: &mut Gallery| g.menu_open = false))
        .item(
            MenuItem::new("delete-row", "Delete...").on_select(|g: &mut Gallery| {
                g.menu_open = false;
                g.dialog = Some("confirm");
            }),
        )
        .open(g.menu_open)
        .on_close(|g: &mut Gallery| g.menu_open = false)
        .build(k, layer);
    let export = Dialog::new("export", "Export frame")
        .child(
            row()
                .gap(space::S2)
                .padding(space::S4)
                .child(
                    Button::new("export-copy", "Copy")
                        .on_press(press("export-copy"))
                        .build(k),
                )
                .child(
                    Button::new("export-done", "Done")
                        .on_press(|g: &mut Gallery| g.dialog = None)
                        .build(k),
                ),
        )
        .open(g.dialog == Some("export"))
        .on_close(|g: &mut Gallery| {
            g.dialog = None;
            g.log.push("close:export".into());
        });
    export.build(k, layer);
    let palette = Dialog::new("palette", "Commands")
        .child(
            row().padding(space::S4).child(
                Button::new("palette-delete", "Delete file...")
                    .on_press(open("confirm"))
                    .build(k),
            ),
        )
        .open(g.dialog == Some("palette"))
        .on_close(|g: &mut Gallery| {
            g.dialog = None;
            g.log.push("close:palette".into());
        });
    palette.build(k, layer);
    confirm(g, k, layer, State::Rest);
    let mut bar = row().gap(space::S2).child(menu);
    if !g.hide_export {
        bar = bar.child(
            Button::new("export-button", "Export...")
                .on_press(open("export"))
                .build(k),
        );
    }
    bar.child(
        Button::new("palette-button", "Palette")
            .on_press(open("palette"))
            .build(k),
    )
    .child(
        Button::new("other-button", "Other")
            .on_press(press("other-button"))
            .build(k),
    )
}

/// A button, a disabled button, a switch, a field and a last button: the order Tab visits is the order of the tree, and the disabled
/// one is not visited.
fn strip(g: &Gallery, k: &rune_kit::Kit) -> El {
    col()
        .gap(space::S2)
        .child(
            Button::new("first", "Save")
                .variant(Variant::Primary)
                .on_press(press("first"))
                .build(k),
        )
        .child(
            Button::new("off", "Cancel")
                .disabled(true)
                .on_press(press("off"))
                .build(k),
        )
        .child(switch("switch", g.on, State::Rest).build(k))
        .child(field(g, "field", "Width", None).build(k))
        .child(
            Button::new("last", "Revoke")
                .variant(Variant::Destructive)
                .on_press(press("last"))
                .build(k),
        )
}

/// The view of a page.
pub fn view(g: &Gallery, cx: &mut Cx<Gallery>) -> El {
    let k = bound::shared_kit(g.theme);
    let k = &*k;
    let state = g.forced();
    let selected = g.six == Six::Selected;
    let mut layer = Vec::new();
    let body = match g.kind {
        Kind::Primary => Button::new("subject", "Save")
            .variant(Variant::Primary)
            .state(state)
            .on_press(press("subject"))
            .build(k),
        Kind::Secondary => Button::new("subject", "Cancel")
            .state(state)
            .on_press(press("subject"))
            .build(k),
        Kind::Destructive => Button::new("subject", "Revoke")
            .variant(Variant::Destructive)
            .state(state)
            .on_press(press("subject"))
            .build(k),
        Kind::Ghost => Button::new("subject", "Reset")
            .variant(Variant::Ghost)
            .state(state)
            .on_press(press("subject"))
            .build(k),
        Kind::Toggle => Button::new("subject", "Snap to grid")
            .toggle(selected)
            .state(state)
            .on_press(press("subject"))
            .build(k),
        Kind::Icon => IconButton::new("subject", "Search layers", k.glyph.search)
            .pressed(selected)
            .state(state)
            .on_press(press("subject"))
            .build(k),
        Kind::Field => field(g, "subject", "Width", None).build(k),
        Kind::FieldError => {
            field(g, "subject", "Width", Some("Enter a number from 1 to 4096")).build(k)
        }
        Kind::TextArea => textarea(g).build(k),
        Kind::Switch => switch("subject", g.on, state).build(k),
        Kind::Segmented => segmented(g, k),
        Kind::Tabs => tabs(g, k),
        Kind::Tooltip => tooltips(g, k, &mut layer),
        Kind::Menu => menu(g, k, &mut layer),
        Kind::Popover => popover(g, k, &mut layer),
        Kind::Dialog => dialog(g, k, &mut layer),
        Kind::Handoff => handoff(g, k, &mut layer),
        Kind::Strip => strip(g, k),
    };
    let page = col()
        .key("page")
        .w_full()
        .h_full()
        .fill(colour(g.theme, Colour::Canvas))
        .padding(space::S4)
        .items_start()
        .child(el().w(size::SIDEBAR).child(body));
    // A scene with overlays is rooted as the kit asks; one without keeps its page as it is.
    if matches!(
        g.kind,
        Kind::Tooltip | Kind::Menu | Kind::Popover | Kind::Dialog | Kind::Handoff
    ) {
        controls::mount(cx, k, page, layer)
    } else {
        cx.help_look(tooltip::look(k));
        page
    }
}
