//! The controls a scene can show, the six states of `/?states`, and the size of the page of each kind.

/// The size of the page of a scene, in points.
pub const WINDOW: (f32, f32) = (360.0, 150.0);

/// The size of the page of a scene that draws overlays taller than a control, in points.
pub const TALL: (f32, f32) = (360.0, 280.0);

impl Kind {
    /// The size of the page of this kind of scene.
    pub fn window(self) -> (f32, f32) {
        if matches!(
            self,
            Kind::Menu | Kind::Popover | Kind::Dialog | Kind::Handoff
        ) {
            TALL
        } else {
            WINDOW
        }
    }
}

/// The control a scene shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Secondary,
    Destructive,
    Ghost,
    Toggle,
    Icon,
    Field,
    FieldError,
    TextArea,
    Switch,
    Segmented,
    Tabs,
    Tooltip,
    Menu,
    Popover,
    Dialog,
    /// The scene of the focus rules (`tests/focus.rs`): a menu, three buttons and three dialogs. It has no golden.
    Handoff,
    /// Four controls in a row, enabled and disabled, in the order Tab visits them (keyboard tests).
    Strip,
}

impl Kind {
    /// Every control of the goldens, in a stable order.
    pub const ALL: [Kind; 16] = [
        Kind::Primary,
        Kind::Secondary,
        Kind::Destructive,
        Kind::Ghost,
        Kind::Toggle,
        Kind::Icon,
        Kind::Field,
        Kind::FieldError,
        Kind::TextArea,
        Kind::Switch,
        Kind::Segmented,
        Kind::Tabs,
        Kind::Tooltip,
        Kind::Menu,
        Kind::Popover,
        Kind::Dialog,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Kind::Primary => "button-primary",
            Kind::Secondary => "button-secondary",
            Kind::Destructive => "button-destructive",
            Kind::Ghost => "button-ghost",
            Kind::Toggle => "button-toggle",
            Kind::Icon => "icon-button",
            Kind::Field => "field",
            Kind::FieldError => "field-error",
            Kind::TextArea => "textarea",
            Kind::Switch => "switch",
            Kind::Segmented => "segmented",
            Kind::Tabs => "tabs",
            Kind::Tooltip => "tooltip",
            Kind::Menu => "menu",
            Kind::Popover => "popover",
            Kind::Dialog => "dialog",
            Kind::Handoff => "handoff",
            Kind::Strip => "strip",
        }
    }

    /// The states the control has: a text button is never selected, and a field is neither pressed nor selected.
    pub fn states(self) -> &'static [Six] {
        use Six::*;
        match self {
            Kind::Primary | Kind::Secondary | Kind::Destructive | Kind::Ghost => {
                &[Default, Hover, Pressed, Focus, Disabled]
            }
            Kind::Toggle | Kind::Icon | Kind::Switch => {
                &[Default, Hover, Pressed, Focus, Disabled, Selected]
            }
            Kind::Tabs | Kind::Segmented => &[Default, Hover, Pressed, Focus, Disabled, Selected],
            Kind::Tooltip => &[Default, Hover, Focus, Disabled],
            Kind::Menu => &[Default, Hover, Disabled],
            Kind::Popover | Kind::Dialog => &[Default, Hover, Pressed, Focus, Disabled],
            Kind::Handoff => &[Default],
            Kind::Field | Kind::FieldError | Kind::TextArea | Kind::Strip => {
                &[Default, Hover, Focus, Disabled]
            }
        }
    }
}

/// The six states of `/?states`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Six {
    Default,
    Hover,
    Pressed,
    Focus,
    Disabled,
    Selected,
}

impl Six {
    pub const fn name(self) -> &'static str {
        match self {
            Six::Default => "default",
            Six::Hover => "hover",
            Six::Pressed => "pressed",
            Six::Focus => "focus",
            Six::Disabled => "disabled",
            Six::Selected => "selected",
        }
    }
}
