//! What every section builds from: the kit, the node, where the view state and the action sender are, and the one way a typed
//! field is made (its text is the shell's edit, and a commit is `Action::Typed`).
//!
//! A context can also run with nothing drawn (`collecting`): the sections call the same builders, which then only note the key and
//! the text of each field, so [`PanelUi::sync`](crate::PanelUi::sync) knows the fields of the view without a second list.

use crate::ui::{Access, Host, Send};
use meldframe_app_model::{Action, Properties, Property, TextField, TypedText};
use meldframe_ui_rune::bound::{Colour as C, Theme, colour, font_size, font_weight, text_style};
use meldframe_ui_rune::controls::{Field, FieldSize, Kit, Switch};
use rune::{El, TextEdit, Tx, el, text};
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
    wire: Option<Wire<'a, S>>,
    record: RefCell<Vec<(String, String)>>,
}

struct Wire<'a, S> {
    ui: &'a crate::PanelUi,
    host: &'a Host<S>,
}

impl<'a, S: 'static> Ctx<'a, S> {
    pub fn new(kit: &'a Kit, p: &'a Properties, ui: &'a crate::PanelUi, host: &'a Host<S>) -> Self {
        Ctx {
            kit,
            theme: if kit.dark { Theme::Dark } else { Theme::Light },
            p,
            wire: Some(Wire { ui, host }),
            record: RefCell::new(Vec::new()),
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
        let (id, name): (String, String) = (self.p.id.clone(), key.to_owned());
        let mut f = Field::new("field", label, value, edit)
            .size(FieldSize::Default)
            .disabled(o.disabled);
        if let Some(p) = o.placeholder {
            f = f.placeholder(p);
        }
        f.on_edit(clone_edit(ui.clone(), name.clone()))
            .on_commit(move |s: &mut S, _: &mut Tx| {
                let typed = ui(s).typed(&name);
                send(
                    s,
                    Action::Typed {
                        entry: TypedText::Property {
                            id: id.clone(),
                            field: field.clone(),
                            text: typed,
                        },
                    },
                );
                ui(s).revert(&name);
            })
            .on_cancel(|_: &mut S, _: &mut Tx| {})
            .build(self.kit)
            .key(format!("prop-{key}"))
    }

    /// What a choice of a segmented control sends: the property for the choice `i`, and nothing when the node has it already.
    pub fn choose(
        &self,
        now: usize,
        property: impl Fn(usize) -> Property + 'static,
    ) -> impl Fn(&mut S, usize) + 'static {
        let (send, id) = (self.sender(), self.p.id.clone());
        move |s: &mut S, i: usize| {
            if i != now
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

    pub fn sender(&self) -> Option<Send<S>> {
        self.wire.as_ref().map(|w| w.host.send.clone())
    }
}

impl<'a> Ctx<'a, ()> {
    /// A context that draws nothing and notes each typed field.
    pub fn collecting(kit: &'a Kit, p: &'a Properties) -> Self {
        Ctx {
            kit,
            theme: if kit.dark { Theme::Dark } else { Theme::Light },
            p,
            wire: None,
            record: RefCell::new(Vec::new()),
        }
    }

    /// The fields the sections made, as their key and the text the app layer shows.
    pub fn fields(self) -> Vec<(String, String)> {
        crate::panel::sections(&self);
        self.record.into_inner()
    }
}

fn clone_edit<S: 'static>(
    ui: Access<S>,
    name: String,
) -> impl for<'x> Fn(&'x mut S) -> &'x mut TextEdit + 'static {
    move |s: &mut S| ui(s).edit_mut(&name)
}
