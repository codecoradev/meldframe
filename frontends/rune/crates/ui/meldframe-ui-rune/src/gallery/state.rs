//! The state of a page of the gallery: the scene, what the shell would hold for it, and what the controls reported.

use super::{Kind, Six};
use crate::bound::Theme;
use crate::controls::State;
use rune::TextEdit;

/// The text a field starts with, in the edit and as the app layer's value.
const FIELD_TEXT: &str = "240";

/// The text a multi-line field starts with.
const AREA_TEXT: &str = ":root {\n  --radius: 8px;\n}";

/// The state of a page of the gallery: the scene, the shell-side value a field shows, and what the controls did.
#[derive(Debug)]
pub struct Gallery {
    pub kind: Kind,
    pub theme: Theme,
    pub six: Six,
    /// The edit a field shows: it lives here, in the shell's state, and Rune writes the keystrokes into it.
    pub edit: TextEdit,
    /// The text the app layer shows in the field. A commit sets it to the edit's text, as the app layer accepting it would;
    /// with `refuse` set it stays, as when the app layer refuses the text.
    pub value: String,
    /// Whether the app layer refuses a committed text (the page keeps its `value`).
    pub refuse: bool,
    /// Whether the switch is on (the app layer's answer, here the page's own).
    pub on: bool,
    /// The id of the selected tab (the app layer's answer, here the page's own).
    pub tab: String,
    /// The id of the chosen segment (the app layer's answer, here the page's own).
    pub segment: String,
    /// Whether the menu and the popover of their scenes are open (the shell's answer, here the page's own).
    pub menu_open: bool,
    pub popover_open: bool,
    /// The dialog that is open, by key (`confirm`, `export`, `palette`), none for none.
    pub dialog: Option<&'static str>,
    /// Whether the button that opens the export dialog is left out of the page (the opener went away).
    pub hide_export: bool,
    /// What the controls reported, in order: `press:<key>`, `toggle`, `select:<id>`, `segment:<id>`, `commit:<text>`, `cancel`, `close` and `close:<dialog>`.
    pub log: Vec<String>,
}

impl Gallery {
    pub fn new(kind: Kind, six: Six, theme: Theme) -> Gallery {
        let text = if kind == Kind::TextArea {
            AREA_TEXT
        } else {
            FIELD_TEXT
        };
        Gallery {
            kind,
            theme,
            six,
            edit: TextEdit::new(text),
            value: text.to_owned(),
            refuse: false,
            on: six == Six::Selected,
            tab: "design".to_owned(),
            segment: "1".to_owned(),
            menu_open: kind == Kind::Menu,
            popover_open: kind == Kind::Popover,
            dialog: (kind == Kind::Dialog).then_some("confirm"),
            hide_export: false,
            log: Vec::new(),
        }
    }

    pub(super) fn forced(&self) -> State {
        match self.six {
            Six::Hover => State::Hover,
            Six::Pressed => State::Pressed,
            Six::Focus => State::Focus,
            Six::Disabled => State::Disabled,
            Six::Default | Six::Selected => State::Rest,
        }
    }
}
