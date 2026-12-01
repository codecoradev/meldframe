//! The plain data of the dialog's view state: the tab, the file shown, the line the last copy or save said, and the view that holds them.

/// The tab of the dialog.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Html,
    Png,
}

/// The file the HTML tab shows, copies and saves: the document, or the stylesheet that goes with the Tailwind form.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Shown {
    #[default]
    Html,
    Css,
}

/// The line the last copy or save said: whether it worked, and in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub ok: bool,
    pub text: String,
}

/// The view state of the dialog: what it shows apart from the app layer's contents.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct View {
    pub tab: Tab,
    pub shown: Shown,
    pub said: Option<Said>,
}
