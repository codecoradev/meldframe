//! The panel: the name of the node, then its sections in the order of the boards, or the empty state.

use crate::appearance::appearance;
use crate::border::border;
use crate::cell::cell;
use crate::ctx::{Ctx, Opts};
use crate::fill::fill;
use crate::frame::{position, size};
use crate::layout::layout;
use crate::placement::placement;
use crate::shadow::shadow;
use crate::text::text_section;
use crate::ui::{Host, PanelUi};
use meldframe_app_model::{AppState, AssetsState, Picker, Properties, TextField};
use meldframe_ui_rune::bound::{
    Colour as C, HAIRLINE, Theme, colour, font_size, font_weight, shared_kit, space, text_style,
};
use meldframe_ui_rune::controls::Kit;
use rune::{El, col, text};

/// What the panel draws from the app layer.
#[derive(Debug, Clone, Copy)]
pub struct View<'a> {
    /// The values of the one selected node, none when no node or several are selected.
    pub properties: Option<&'a Properties>,
    /// How many nodes are selected: the empty state says which case it is.
    pub selected: usize,
    /// The bind picker of the app state: open on at most one field of the selected node.
    pub picker: Option<&'a Picker>,
    /// The image picker of the app state (open for at most one node) and the images it has read.
    pub assets: &'a AssetsState,
}

impl<'a> View<'a> {
    pub fn of(state: &'a AppState) -> View<'a> {
        View {
            properties: state.properties.as_ref(),
            selected: state.selection.len(),
            picker: state.picker.as_ref(),
            assets: &state.assets,
        }
    }
}

/// The sections of the node the context is for, in order: the header with the name, then those the node has.
pub(crate) fn sections<S: 'static>(ctx: &Ctx<S>) -> Vec<El> {
    let has = ctx.p.sections;
    let header = col()
        .key("header")
        .w_full()
        .px(space::S4)
        .pt(space::S4)
        .child(ctx.typed(
            "name",
            "Name",
            ctx.p.name.clone(),
            TextField::Name {},
            Opts::default(),
        ));
    let mut all = vec![header, position(ctx), size(ctx)];
    if has.layout {
        all.push(layout(ctx));
    }
    if ctx.p.parent_grid {
        all.push(cell(ctx));
    }
    if has.placement {
        all.push(placement(ctx));
    }
    all.push(appearance(ctx));
    if has.font_size {
        all.push(text_section(ctx));
    }
    all.push(fill(ctx));
    all.push(border(ctx));
    all.push(shadow(ctx));
    all
}

impl PanelUi {
    /// Bring every field in step with the app layer: a field takes the app layer's text when it changed (another actor, an undo), the
    /// drafts of another node are forgotten, and a field that left the panel is dropped. The fields are the view's own: the same
    /// sections run once with nothing drawn.
    ///
    /// Cost: this runs the whole `sections` builder with a collecting context, so every element of the panel is built and discarded on
    /// each change (only the image tiles are skipped), and the cost of building the panel about doubles for each change the host syncs.
    /// A reviewer measured, in a release build, about 8.3 ms for a dispatch with 200 tiles open (about 1.4 ms a frame), linear to about
    /// 20 ms at 500 tiles; a debug build was not timed and no budget is set.
    pub fn sync(&mut self, view: &View) {
        let Some(p) = view.properties else {
            self.clear();
            return;
        };
        let kit = shared_kit(Theme::Dark);
        let ctx = Ctx::<()>::collecting(&kit, p, view.picker);
        sections(&ctx);
        self.apply(&p.id, ctx.into_fields());
    }
}

/// The Properties panel: `view` is what the app layer says, `ui` the panel's edits (kept in step with [`PanelUi::sync`]) and
/// `host` where they live and how an action is sent. The overlays the sections open (the menu of the font weight) are left in `layer`,
/// for the host to mount above the page with `controls::mount`.
pub fn properties_panel<S: 'static>(
    kit: &Kit,
    host: &Host<S>,
    ui: &PanelUi,
    view: View,
    layer: &mut Vec<El>,
) -> El {
    let theme = if kit.dark { Theme::Dark } else { Theme::Light };
    let c = |role| colour(theme, role);
    let root = col()
        .key("properties")
        .role("group")
        .label("Properties")
        .instant_changes()
        .w_full()
        .border_sides([HAIRLINE, 0.0, 0.0, 0.0], c(C::Hairline));
    let Some(p) = view.properties else {
        let (title, hint) = if view.selected > 1 {
            (
                format!("{} nodes selected", view.selected),
                "Select one node to edit its properties.",
            )
        } else {
            (
                "Nothing selected".to_owned(),
                "Select a frame, a shape or text on the canvas to edit it.",
            )
        };
        return root.child(
            col()
                .key("properties-empty")
                .w_full()
                .gap(space::S1)
                .px(space::S4)
                .py(space::S4)
                .child(
                    text(title)
                        .key("title")
                        .role("heading")
                        .font(text_style(font_size::BODY, font_weight::SEMIBOLD))
                        .color(c(C::TextStrong)),
                )
                .child(
                    text(hint)
                        .key("hint")
                        .font(text_style(font_size::SMALL, font_weight::REGULAR))
                        .color(c(C::TextMuted))
                        .wrap()
                        .w_full(),
                ),
        );
    };
    let ctx = Ctx::new(kit, p, view.picker, view.assets, ui, host);
    let panel = sections(&ctx).into_iter().fold(root, |r, s| r.child(s));
    layer.extend(ctx.take_overlays());
    panel
}
