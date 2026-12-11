//! The Design side of the right card: the Variables section, the Properties panel and the Export section, and the dialogs they open
//! (E8.3.3).
//!
//! The order is the web copy's (`apps/web/src/Editor.svelte`): the Variables section, folded by its own button (`Action::TogglePanel`),
//! then the Properties panel, then the Export section (`export`; the Activity tab is `activity`). Each panel is a feature-ui crate
//! that holds no state and no rule (U2): it draws `AppState` and sends what a person does. The shell keeps what the crates ask the host
//! to keep, one view state for each panel (the text of its fields, the lanes of the Activity panel, the tab of the Export dialog),
//! brings them in step after every dispatch (`State::settle` calls [`PanelsUi::sync`]), and turns a request into an action for the
//! app layer.
//!
//! The dialogs and the pickers are mounted in the layer above the page whatever the card is doing: the manage view and Import variables
//! are the app layer's state (`manage.open`, `variables_io`), the Export dialog is (`export.dialog`), and so is the question of the
//! Activity panel (`confirm`); they stay when the right card folds or the tab changes while one is open (a tab change closes the
//! question: the app layer's rule). The weight menu and the bind picker are drawn by the Properties panel and so go with it.
//!
//! Not done here: a file read for Import variables (`Out::ChooseImportFile`: `meldframe-io-core` has no trait for a file to read and no
//! os adapter exists, so the button does nothing visible), and the Export variables dialog, which no crate draws yet. Its button is
//! drawn disabled (`Host::without_export`): an open Export variables dialog that nothing draws holds the plain keys
//! (`App::dialog_open`), stops the palette and cannot be closed by anything on screen, so the shell must not be able to open it.

use crate::{State, activity, export};
use meldframe_app::{Action, AppState, Event, Panel, Picker, Properties, RightTab};
use meldframe_ui_rune::bound::space;
use meldframe_ui_rune::controls::{Button, Kit, Size};
use properties_ui_rune as properties;
use rune::{El, col};
use variables_ui_rune as variables;

/// What the Properties panel was last brought in step with: the two things its fields are made from.
#[derive(Debug)]
struct Synced {
    properties: Option<Properties>,
    picker: Option<Picker>,
}

/// The view state the panels keep between frames: the text of each of their fields, the lanes the person opened in the Activity panel
/// and the line that panel says.
#[derive(Debug, Default)]
pub(crate) struct PanelsUi {
    properties: properties::PanelUi,
    variables: variables::PanelUi,
    pub(crate) activity: activity_ui_rune::PanelUi,
    pub(crate) export: export_ui_rune::ExportUi,
    /// The line the access screens say (a refusal), which the events of each dispatch feed while a screen is open.
    pub(crate) access: access_ui_rune::PanelUi,
    /// The draft of the title being edited on the file list page.
    pub(crate) files: files_ui_rune::FilesUi,
    /// What the Properties panel was last synced with, none while its body is not drawn.
    last: Option<Synced>,
    /// How many syncs each panel really ran, for the tests (`State::panel_syncs`).
    runs: (usize, usize),
}

/// Whether the right card draws the Design body: the card is open and on the Design tab. The editor root builds the Properties panel
/// then and only then, and the shell syncs its fields then and only then.
pub(crate) fn design_shown(app: &AppState) -> bool {
    app.panels.properties && app.right_tab == RightTab::Design
}

impl PanelsUi {
    /// The fields in step with the app layer, as a panel asks of its host after every change: a value another actor or an undo
    /// changed shows in its field, and a text the app layer refused or found to be no change goes back to what the app layer shows.
    ///
    /// The Properties panel's sync builds every section once more (with the 200 tiles of the image picker open about 8 ms in a release
    /// build, by the crate's own doc), and the fields are made from `AppState::properties` and `picker` alone, so it runs only when
    /// either differs from what it last ran with: a pointer move, a tick or a change of something else does not pay for it. It does
    /// not run while the Design body is not drawn, and the first time the body is drawn again it runs afresh (the panel forgets the
    /// open weight menu and its drafts when the body goes). The Variables side runs every time: its sync is cheap (the rows of a
    /// panel of at most 200 variables) and the import dialog's keeps flags that follow the app layer's state and its own edits, so the
    /// same state is not a promise of the same flags.
    pub(crate) fn sync(&mut self, app: &AppState) {
        // The Export dialog's view starts again whenever the dialog closes or moves to another frame, whoever dispatched it.
        self.export.sync(app.export.dialog.as_ref());
        self.files.sync(&app.files);
        self.variables.sync(app);
        self.runs.1 += 1;
        if !design_shown(app) {
            if self.last.take().is_some() {
                self.properties.sync(&properties::View {
                    properties: None,
                    ..properties::View::of(app)
                });
            }
            return;
        }
        let same = self
            .last
            .as_ref()
            .is_some_and(|l| l.properties == app.properties && l.picker == app.picker);
        if same {
            return;
        }
        self.properties.sync(&properties::View::of(app));
        self.runs.0 += 1;
        self.last = Some(Synced {
            properties: app.properties.clone(),
            picker: app.picker.clone(),
        });
    }

    /// Ask the Import variables dialog's field to take the focus when the dialog has just opened (`poll`, after every handler).
    pub(crate) fn focus_import(&mut self, tx: &mut rune::Tx) {
        self.variables.focus_import_field(tx);
    }

    /// What the events of one dispatch say to the Activity panel's status line (a refusal, a revert, a restore, a checkpoint made):
    /// only while the panel is on screen, and the line goes when the tab is left.
    pub(crate) fn saw(&mut self, app: &AppState, events: &[Event]) {
        // The access screens' line, while one of them is open, and gone when both are closed.
        if meldframe_app::access_view::screen_open(&app.access) {
            self.access.saw(events);
        } else {
            self.access.closed();
        }
        if activity::shown(app) {
            self.activity.saw(events);
        } else {
            self.activity.message = None;
        }
    }

    /// How many times the Properties panel and the Variables panel were really synced.
    pub(crate) fn runs(&self) -> (usize, usize) {
        self.runs
    }
}

fn properties_host() -> properties::Host<State> {
    properties::Host::new(
        |s: &mut State| &mut s.panels.properties,
        |s: &mut State, action| s.act(action),
    )
}

fn variables_host() -> variables::Host<State> {
    variables::Host::new(
        |s: &mut State| &mut s.panels.variables,
        |s: &mut State, out| match out {
            variables::Out::Action(action) => s.act(action),
            // No os adapter reads a file yet (E8.3.8): nothing is shown, and the ticket is left to go stale.
            variables::Out::ChooseImportFile(_) => {}
        },
    )
    // The Export variables dialog has no view yet, and an open one that nothing draws would hold the keys: its button is disabled.
    .without_export()
}

/// The Variables section: a button with its name that folds it, and the panel while it is open.
fn variables_section(state: &State, k: &Kit) -> El {
    let open = state.app.state().panels.variables;
    let toggle = Button::new("toggle-variables", "Variables")
        .size(Size::Small)
        .toggle(open)
        .on_press(|s: &mut State| {
            s.act(Action::TogglePanel {
                panel: Panel::Variables,
            });
        })
        .build(k);
    let section = col()
        .key("variables-section")
        .role("group")
        .label("Variables")
        .w_full()
        .gap(space::S3)
        .px(space::S4)
        .py(space::S4)
        .child(toggle);
    if open {
        section.child(variables::variables_panel(
            k,
            &variables_host(),
            &state.panels.variables,
            variables::View::of(state.app.state()),
        ))
    } else {
        section
    }
}

/// The body of the Design side: the Variables section, the Properties panel and, for a selected frame, the Export section. The menu and
/// the picker the Properties panel opens are left in `layer`.
pub(crate) fn design(state: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let properties = properties::properties_panel(
        k,
        &properties_host(),
        &state.panels.properties,
        properties::View::of(state.app.state()),
        layer,
    );
    let design = col()
        .key("design-panel")
        .w_full()
        .child(variables_section(state, k))
        .child(properties);
    match export::section_of(state) {
        Some(section) => design.child(section),
        None => design,
    }
}

/// The dialogs of the Variables section and the Export dialog, in `layer` while the app layer says each is open, whether the card
/// shows or not.
pub(crate) fn dialogs(state: &State, k: &Kit, layer: &mut Vec<El>) {
    let host = variables_host();
    let view = variables::View::of(state.app.state());
    variables::manage_dialog(k, &host, &state.panels.variables, view, layer);
    variables::import_dialog(k, &host, &state.panels.variables, view, layer);
    export::dialog_of(state, layer);
    crate::access::dialogs(state, layer);
}
