//! The manage view: a dialog with the collections of the file on the left, the one chosen on the right, and the form that adds a collection.
//!
//! Whether it is open, the collection shown and the drafts of the forms are the app layer's (`AppState::manage`, `Action::Manage`); this draws
//! them and sends the actions. It draws the rows of the Variables panel (`AppState::variables`), so the app layer clears the search when
//! the view opens, and a search that is on says so above the list.

use crate::keys;
use crate::manage_detail::detail;
use crate::manage_form::{Form, name_form};
use crate::manage_question::question;
use crate::ui::{Host, Out, PanelUi};
use crate::view::View;
use meldframe_app_model::{Action, CollectionRow, ManageOp, VariableEntity};
use meldframe_ui_rune::bound::{self, Colour as C, Theme, colour, size, space};
use meldframe_ui_rune::controls::{Button, Dialog, Kit, Size, Variant};
use meldframe_ui_rune::words::{name_of, plural};
use rune::{El, ScrollSpec, col, row, text};
use std::rc::Rc;

/// The collection the view shows: the one the app layer says (`ManageState::shown`).
fn shown<'a>(v: &'a View<'a>) -> Option<&'a CollectionRow> {
    v.panel
        .collections
        .iter()
        .find(|c| Some(&c.id) == v.manage.shown.as_ref())
}

/// The column of collections: one button each (the chosen one is on) with its counts, and the form that adds one.
fn collections<S: 'static>(kit: &Kit, host: &Host<S>, ui: &PanelUi, v: &View) -> El {
    let theme = if kit.dark { Theme::Dark } else { Theme::Light };
    let mut list = col()
        .key("manage-collections")
        .role("list")
        .label("Collections")
        .w_full()
        .gap(space::S1);
    for c in &v.panel.collections {
        let on = Some(&c.id) == v.manage.shown.as_ref();
        let (send, id) = (host.send.clone(), c.id.clone());
        let button = Button::new("collection", name_of(&c.name))
            .variant(Variant::Ghost)
            .size(Size::Small)
            .toggle(on)
            .on_press(move |s: &mut S| {
                send(
                    s,
                    Out::Action(Action::Manage {
                        op: ManageOp::Choose { id: id.clone() },
                    }),
                );
            })
            .build(kit)
            .key(keys::collection("manage-collection", &c.id));
        list = list.child(
            col().w_full().child(button).child(
                text(format!(
                    "{} \u{b7} {}",
                    plural(c.matched, "variable", "variables"),
                    plural(c.modes.len(), "mode", "modes")
                ))
                .key(keys::collection("manage-collection-counts", &c.id))
                .font(bound::text_style(
                    bound::font_size::CAPTION,
                    bound::font_weight::REGULAR,
                ))
                .color(colour(theme, C::TextMuted))
                .px(space::S3),
            ),
        );
    }
    let form = Form {
        entity: VariableEntity::Collection,
        id: "collection",
        label: "New collection name",
        submit: "Add collection",
        placeholder: "color",
        draft: &v.manage.drafts.collection,
        limits: &v.manage.limits,
    };
    let add: Rc<dyn Fn(String) -> Action> = Rc::new(|name| Action::CreateCollection { name });
    let mut out = col()
        .key("manage-list")
        .w_full()
        .gap(space::S3)
        .padding(space::S4)
        .child(
            text("Collections")
                .key("manage-collections-title")
                .role("heading")
                .font(bound::text_style(
                    bound::font_size::BODY,
                    bound::font_weight::SEMIBOLD,
                ))
                .color(colour(theme, C::TextStrong)),
        );
    if v.panel.collections.is_empty() {
        out = out.child(
            text("This file has no collections yet. Add one to start.")
                .key("manage-no-collections")
                .font(bound::text_style(
                    bound::font_size::SMALL,
                    bound::font_weight::REGULAR,
                ))
                .color(colour(theme, C::TextMuted))
                .wrap()
                .w_full(),
        );
    }
    out.child(list)
        .child(name_form(kit, host, ui, &form, None, add))
}

/// The line above the list when the counts are partial: the search of the panel narrows the list, or the file has more variables than it holds.
fn partial<S: 'static>(kit: &Kit, host: &Host<S>, v: &View) -> Option<El> {
    let theme = if kit.dark { Theme::Dark } else { Theme::Light };
    let searching = !v.panel.query.trim().is_empty();
    let cut = v
        .panel
        .collections
        .iter()
        .any(|c| c.matched > c.variables.len());
    if !searching && !cut {
        return None;
    }
    let words = if searching {
        "The search of the Variables panel narrows this list, so the counts cover only what it matches."
    } else {
        "This file has more variables than the list holds, so some counts are partial."
    };
    let mut line = row()
        .key("manage-partial")
        .w_full()
        .gap(space::S3)
        .items_center()
        .px(space::S4)
        .py(space::S2)
        .fill(colour(theme, C::WarningBg))
        .child(
            text(words)
                .key("text")
                .font(bound::text_style(
                    bound::font_size::SMALL,
                    bound::font_weight::REGULAR,
                ))
                .color(colour(theme, C::TextStrong))
                .wrap()
                .grow(1.0)
                .min_w(0.0),
        );
    if searching {
        let send = host.send.clone();
        line = line.child(
            Button::new("clear-search", "Clear search")
                .size(Size::Small)
                .on_press(move |s: &mut S| {
                    send(
                        s,
                        Out::Action(Action::SetVariablesQuery {
                            query: String::new(),
                        }),
                    );
                })
                .build(kit)
                .key("manage-clear-search"),
        );
    }
    Some(line)
}

/// The manage view, in `layer` while the app layer says it is open.
pub fn manage_dialog<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    ui: &PanelUi,
    v: View,
    layer: &mut Vec<El>,
) {
    let send = host.send.clone();
    let mut body = col().key("manage").w_full();
    if let Some(p) = partial(kit, host, &v) {
        body = body.child(p);
    }
    let main = row()
        .w_full()
        .child(col().w(size::FILES).child(collections(kit, host, ui, &v)))
        .child(
            col()
                .key("manage-detail-pane")
                .grow(1.0)
                .min_w(0.0)
                .max_h(size::CHAT + size::LAYERS)
                .scroll(ScrollSpec::default())
                .children(v.manage.removal.as_ref().map(|r| {
                    col()
                        .w_full()
                        .padding(space::S4)
                        .child(question(kit, host, r))
                }))
                .children(shown(&v).map(|c| detail(kit, host, ui, c, v.panel, v.manage))),
        );
    Dialog::new("manage-dialog", "Manage variables")
        .description("Add and remove collections, modes and variables. A removal asks first, and one undo takes it back.")
        .width(size::ACTIVITY * 2.0)
        .child(body.child(main))
        .open(v.manage.open)
        .on_close(move |s: &mut S| send(s, Out::Action(Action::Manage { op: ManageOp::Close {} })))
        .build(kit, layer);
}
