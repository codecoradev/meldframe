//! What every section builds from: the kit, the node, where the view state and the action sender are, and the one way a typed
//! field is made (its text is the shell's edit, and a commit is `Action::Typed`).
//!
//! A context can also run with nothing drawn (`collecting`): the sections call the same builders, which then only note the key and
//! the text of each field, so [`PanelUi::sync`](crate::PanelUi::sync) knows the fields of the view without a second list.

use crate::swatch::swatch;
use crate::ui::PanelUi;
use crate::ui::{Access, Host, Send};
use meldframe_app_model::{
    Action, AssetsState, Picker, Properties, Property, TextField, TypedText,
};
use meldframe_ui_rune::bound::{
    Colour as C, Theme, colour, font_size, font_weight, space, text_style,
};
use meldframe_ui_rune::controls::{Field, FieldSize, Kit, Switch};
use meldframe_ui_rune::drafts::HasDrafts;
use rune::{El, TextEdit, Tx, el, row, text};
use std::cell::RefCell;

/// How a typed field differs from the plain one.
#[derive(Default, Clone, Copy)]
pub(crate) struct Opts<'a> {
    pub disabled: bool,
    /// Shown while the field is empty (`Mixed` for a value the parts of a whole do not share).
    pub placeholder: Option<&'a str>,
}

pub(crate) struct Ctx<'a, S> {
    pub kit: &'a Kit,
    pub theme: Theme,
    pub p: &'a Properties,
    /// The bind picker of the app state, when it is open (on any field of any node).
    pub picker: Option<&'a Picker>,
    /// The image picker of the app state; none while the panel only collects its fields.
    pub assets: Option<&'a AssetsState>,
    wire: Option<Wire<'a, S>>,
    record: RefCell<Vec<(String, String)>>,
    /// The overlays the sections left (an open menu), for the host to mount above the page.
    layer: RefCell<Vec<El>>,
}

struct Wire<'a, S> {
    ui: &'a PanelUi,
    host: &'a Host<S>,
}

impl<'a, S: 'static> Ctx<'a, S> {
    pub fn new(
        kit: &'a Kit,
        p: &'a Properties,
        picker: Option<&'a Picker>,
        assets: &'a AssetsState,
        ui: &'a PanelUi,
        host: &'a Host<S>,
    ) -> Self {
        Ctx {
            kit,
            theme: if kit.dark { Theme::Dark } else { Theme::Light },
            p,
            picker,
            assets: Some(assets),
            wire: Some(Wire { ui, host }),
            record: RefCell::new(Vec::new()),
            layer: RefCell::new(Vec::new()),
        }
    }

    pub fn c(&self, role: C) -> rune::Color {
        colour(self.theme, role)
    }

    /// A line of text of the panel: the small size, in `role`.
    pub fn label(&self, words: impl Into<String>, role: C) -> El {
        text(words)
            .font(text_style(font_size::SMALL, font_weight::REGULAR))
            .color(self.c(role))
            .wrap()
            .w_full()
    }

    /// A field of the selected node that takes typed text. `key` names it in the tree and in the view state, `value` is the text the
    /// app layer shows (it replaces the edit when it changes), and a commit is sent as `Action::Typed` for `field`.
    pub fn typed(&self, key: &str, label: &str, value: String, field: TextField, o: Opts) -> El {
        let id = self.p.id.clone();
        self.text_field(key, label, value, o, None, move |text| Action::Typed {
            entry: TypedText::Property {
                id: id.clone(),
                field: field.clone(),
                text,
            },
        })
    }

    /// A text field whose commit sends the action `commit` makes of the text typed (the edit is the panel's, and once the action is sent
    /// the field shows the text the app layer showed last: a sync then brings it to the app layer's answer), and whose Escape, after the
    /// field put its text back, sends `escape` when there is one.
    pub fn text_field(
        &self,
        key: &str,
        label: &str,
        value: String,
        o: Opts,
        escape: Option<Action>,
        commit: impl Fn(String) -> Action + 'static,
    ) -> El {
        let Some(wire) = &self.wire else {
            self.record.borrow_mut().push((key.to_owned(), value));
            return el();
        };
        let fallback;
        let edit = match wire.ui.edit(key) {
            Some(e) => e,
            None => {
                fallback = TextEdit::new(value.as_str());
                &fallback
            }
        };
        let (ui, send): (Access<S>, Send<S>) = (wire.host.ui.clone(), wire.host.send.clone());
        let name = key.to_owned();
        let cancel = send.clone();
        let mut f = Field::new("field", label, value, edit)
            .size(FieldSize::Default)
            .disabled(o.disabled);
        if let Some(p) = o.placeholder {
            f = f.placeholder(p);
        }
        f.on_edit(clone_edit(ui.clone(), name.clone()))
            .on_commit(move |s: &mut S, _: &mut Tx| {
                let typed = ui(s).typed(&name);
                send(s, commit(typed));
                ui(s).revert(&name);
            })
            .on_cancel(move |s: &mut S, _: &mut Tx| {
                if let Some(a) = &escape {
                    cancel(s, a.clone());
                }
            })
            .build(self.kit)
            .key(format!("prop-{key}"))
    }

    /// What a choice of a segmented control sends: the property for the choice `i`, and nothing when the node has it already.
    pub fn choose(
        &self,
        now: Option<usize>,
        property: impl Fn(usize) -> Property + 'static,
    ) -> impl Fn(&mut S, usize, &mut Tx) + 'static {
        let (send, id) = (self.sender(), self.p.id.clone());
        move |s: &mut S, i: usize, _: &mut Tx| {
            if Some(i) != now
                && let Some(send) = &send
            {
                send(
                    s,
                    Action::SetProperty {
                        id: id.clone(),
                        property: property(i),
                    },
                );
            }
        }
    }

    /// A switch of the node that says whether `on` is the value of `property`: a toggle asks for the other value.
    pub fn switch(
        &self,
        key: &'static str,
        label: &str,
        on: bool,
        property: fn(bool) -> Property,
    ) -> El {
        let (send, id) = (self.sender(), self.p.id.clone());
        Switch::new(key, label, on)
            .on_toggle(move |s: &mut S| {
                if let Some(send) = &send {
                    send(
                        s,
                        Action::SetProperty {
                            id: id.clone(),
                            property: property(!on),
                        },
                    );
                }
            })
            .build(self.kit)
    }

    /// What pressing a control sends: the `SetProperty` of `property()`.
    pub fn act(&self, property: impl Fn() -> Property + 'static) -> impl Fn(&mut S) + 'static {
        let (send, id) = (self.sender(), self.p.id.clone());
        move |s: &mut S| {
            if let Some(send) = &send {
                send(
                    s,
                    Action::SetProperty {
                        id: id.clone(),
                        property: property(),
                    },
                );
            }
        }
    }

    /// A change of the panel's own view state (`PanelUi`), made when a control is pressed.
    pub fn ui_edit(&self, f: impl Fn(&mut PanelUi) + 'static) -> impl Fn(&mut S) + 'static {
        let ui = self.wire.as_ref().map(|w| w.host.ui.clone());
        move |s: &mut S| {
            if let Some(ui) = &ui {
                f(ui(s));
            }
        }
    }

    /// The tile of the image picker the keyboard cursor is on.
    pub fn tile_cursor(&self) -> usize {
        self.wire.as_ref().map_or(0, |w| w.ui.tile_cursor())
    }

    /// What a tile does when it takes or loses the focus: the cursor follows the focus.
    pub fn focus_cursor(&self, i: usize) -> impl Fn(&mut S, bool, &mut Tx) + 'static {
        let ui = self.wire.as_ref().map(|w| w.host.ui.clone());
        move |s: &mut S, focused: bool, _: &mut Tx| {
            if focused && let Some(ui) = &ui {
                ui(s).set_tile_cursor(i);
            }
        }
    }

    pub fn weight_open(&self) -> bool {
        self.wire.as_ref().is_some_and(|w| w.ui.weight_open())
    }

    /// Leave overlays for the host to mount.
    pub fn overlays(&self, v: Vec<El>) {
        self.layer.borrow_mut().extend(v);
    }

    pub fn take_overlays(&self) -> Vec<El> {
        self.layer.take()
    }

    /// A field that takes a colour: a swatch of it before the field.
    pub fn colour_field(&self, key: &str, label: &str, value: &str, field: TextField) -> El {
        let swatch = swatch(value, self.c(C::Border)).mb(space::S2);
        let field = self
            .typed(key, label, value.to_owned(), field, Opts::default())
            .grow(1.0)
            .min_w(0.0);
        row()
            .key(format!("{key}-row"))
            .w_full()
            .gap(space::S2)
            .items_end()
            .child(swatch)
            .child(field)
    }

    pub fn sender(&self) -> Option<Send<S>> {
        self.wire.as_ref().map(|w| w.host.send.clone())
    }
}

impl<'a> Ctx<'a, ()> {
    /// A context that draws nothing and notes each typed field.
    pub fn collecting(kit: &'a Kit, p: &'a Properties, picker: Option<&'a Picker>) -> Self {
        Ctx {
            kit,
            theme: if kit.dark { Theme::Dark } else { Theme::Light },
            p,
            picker,
            assets: None,
            wire: None,
            record: RefCell::new(Vec::new()),
            layer: RefCell::new(Vec::new()),
        }
    }

    /// The fields the sections made, as their key and the text the app layer shows.
    pub fn into_fields(self) -> Vec<(String, String)> {
        self.record.into_inner()
    }
}

fn clone_edit<S: 'static>(
    ui: Access<S>,
    name: String,
) -> impl for<'x> Fn(&'x mut S) -> &'x mut TextEdit + 'static {
    move |s: &mut S| ui(s).edit_mut(&name)
}
