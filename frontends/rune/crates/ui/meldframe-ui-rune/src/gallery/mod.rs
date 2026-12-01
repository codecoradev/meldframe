//! The controls on a page of their own: one control of one kind in one state and one theme, for a headless run. The tests of
//! the crate keep an element tree golden of every state of every control, and `meldframe-snap --kit <scene>` renders the same
//! scene to a tree dump and a PNG (E8.3.11), so that an agent reads the same dump the golden holds.
//!
//! A scene names a control, a theme and a state of the six of `/?states`: default, hover, pressed, focus, disabled and selected.
//! Hover, pressed and focus are the forced states of the kit (`State`), so a scene needs no pointer; a state a control has no
//! meaning for (a field is never selected) is not a scene.

use crate::bound::Theme;
use crate::controls::State;
use rune::{AppSpec, Env, Runtime, TextEdit};
use serde_json::{Value, json};
use std::cell::Cell;
use std::path::Path;

mod scenes;

use scenes::view;

/// The size of the page of a scene, in points.
pub const WINDOW: (f32, f32) = (360.0, 150.0);

/// The size of the page of a scene that draws overlays taller than a control, in points.
pub const TALL: (f32, f32) = (360.0, 280.0);

impl Kind {
    /// The size of the page of this kind of scene.
    pub fn window(self) -> (f32, f32) {
        if matches!(self, Kind::Menu | Kind::Popover) {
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
    Switch,
    Tabs,
    Tooltip,
    Menu,
    Popover,
    /// Four controls in a row, enabled and disabled, in the order Tab visits them (keyboard tests).
    Strip,
}

impl Kind {
    /// Every control of the goldens, in a stable order.
    pub const ALL: [Kind; 13] = [
        Kind::Primary,
        Kind::Secondary,
        Kind::Destructive,
        Kind::Ghost,
        Kind::Toggle,
        Kind::Icon,
        Kind::Field,
        Kind::FieldError,
        Kind::Switch,
        Kind::Tabs,
        Kind::Tooltip,
        Kind::Menu,
        Kind::Popover,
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
            Kind::Switch => "switch",
            Kind::Tabs => "tabs",
            Kind::Tooltip => "tooltip",
            Kind::Menu => "menu",
            Kind::Popover => "popover",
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
            Kind::Tabs => &[Default, Hover, Pressed, Focus, Disabled, Selected],
            Kind::Tooltip => &[Default, Hover, Focus, Disabled],
            Kind::Menu => &[Default, Hover, Disabled],
            Kind::Popover => &[Default, Hover, Pressed, Focus, Disabled],
            Kind::Field | Kind::FieldError | Kind::Strip => &[Default, Hover, Focus, Disabled],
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

/// The text a field starts with, in the edit and as the app layer's value.
const FIELD_TEXT: &str = "240";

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
    /// Whether the menu and the popover of their scenes are open (the shell's answer, here the page's own).
    pub menu_open: bool,
    pub popover_open: bool,
    /// What the controls reported, in order: `press:<key>`, `toggle`, `select:<id>`, `commit:<text>`, `cancel` and `close`.
    pub log: Vec<String>,
}

impl Gallery {
    pub fn new(kind: Kind, six: Six, theme: Theme) -> Gallery {
        Gallery {
            kind,
            theme,
            six,
            edit: TextEdit::new(FIELD_TEXT),
            value: FIELD_TEXT.to_owned(),
            refuse: false,
            on: six == Six::Selected,
            tab: "design".to_owned(),
            menu_open: kind == Kind::Menu,
            popover_open: kind == Kind::Popover,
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

/// The page headless at scale 1 with its first frames run.
pub fn runtime(g: Gallery) -> Runtime<Gallery> {
    rune::text::set_system_fonts(false);
    let env = Env::new(g.theme == Theme::Dark, 1.0);
    let window = g.kind.window();
    let mut rt = Runtime::new(g, view, window, env);
    for _ in 0..4 {
        if !rt.frame(0.0) && !rt.has_pending_input() {
            break;
        }
    }
    rt
}

/// The page as stable JSON, format `meldframe-kit/1`: the window and one object for each element (`path`, `key`, `role`, `label`,
/// `description`, `text`, `rect` as x, y, width and height in points, `fill`, `border` and `ink` as hex or null, `radius`,
/// `opacity`, `focusable`, `inert`, `parent`), the keys sorted and the numbers rounded to hundredths. The accessibility tree
/// is the `a11y` list: role, name, description, whether it is disabled and its checked state.
pub fn dump(rt: &Runtime<Gallery>) -> Value {
    let round = |v: f32| (f64::from(v) * 100.0).round() / 100.0;
    let elements: Vec<Value> = rt
        .elements()
        .into_iter()
        .map(|e| {
            json!({
                "path": e.path, "key": e.key, "role": e.role, "label": e.label, "description": e.description,
                "text": e.text, "rect": e.rect.map(round), "fill": e.fill.hex(),
                "border": e.border_color.map(|c| c.hex()), "ink": e.text_color.map(|c| c.hex()),
                "radius": round(e.radius), "opacity": round(e.opacity), "focusable": e.focusable,
                "inert": e.inert, "parent": e.parent,
            })
        })
        .collect();
    json!({
        "format": "meldframe-kit/1",
        "window": [rt.window_viewport().0, rt.window_viewport().1],
        "elements": elements,
        "a11y": rt.accessibility_json(),
    })
}

/// A scene by name, `<control>:<state>:<theme>` (`button-primary:hover:dark`), as `meldframe-snap --kit` takes it. A state the
/// control has no meaning for is refused, with the ones it has.
pub fn parse(id: &str) -> Result<Gallery, String> {
    let mut parts = id.split(':');
    let (Some(kind), Some(six), Some(theme), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(format!("{id:?} is not <control>:<state>:<theme>"));
    };
    let kind = Kind::ALL
        .into_iter()
        .chain([Kind::Strip])
        .find(|k| k.name() == kind)
        .ok_or_else(|| {
            format!(
                "no control {kind:?}; the controls are {}",
                names(Kind::ALL.map(Kind::name))
            )
        })?;
    let six = kind
        .states()
        .iter()
        .copied()
        .find(|s| s.name() == six)
        .ok_or_else(|| {
            format!(
                "{} has no state {six:?}; its states are {}",
                kind.name(),
                names(kind.states().iter().map(|s| s.name()))
            )
        })?;
    let theme = Theme::ALL
        .into_iter()
        .find(|t| t.name() == theme)
        .ok_or_else(|| format!("no theme {theme:?}; the themes are dark and light"))?;
    Ok(Gallery::new(kind, six, theme))
}

fn names(all: impl IntoIterator<Item = &'static str>) -> String {
    all.into_iter().collect::<Vec<_>>().join(", ")
}

thread_local! {
    /// The scene the next window starts from: an app spec takes its first state from a plain function.
    static SCENE: Cell<Option<(Kind, Six, Theme)>> = const { Cell::new(None) };
}

fn init() -> Gallery {
    let (kind, six, theme) = SCENE
        .get()
        .expect("a scene was set before the window was made");
    Gallery::new(kind, six, theme)
}

/// The page rendered to the PNG `out` at scale 1 by Rune's headless renderer, on the adapter wgpu finds (the one
/// `VK_ICD_FILENAMES` names, for a software run): the pixels are that adapter's, a picture to look at and to read a pixel of
/// on the same machine, never a golden for another.
pub fn snap(g: &Gallery, out: &Path) -> Result<(), String> {
    rune::text::set_system_fonts(false);
    SCENE.set(Some((g.kind, g.six, g.theme)));
    let (w, h) = g.kind.window();
    let argv = [
        "--snap".to_owned(),
        out.display().to_string(),
        "--size".to_owned(),
        format!("{}x{}", w as u32, h as u32),
        "--scale".to_owned(),
        "1".to_owned(),
    ];
    rune::App::new(AppSpec::new("Meldframe kit", g.kind.window(), init, view))
        .args(argv)
        .try_run()
        .map_err(|e| format!("{e:?}"))
}
