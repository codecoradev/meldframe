//! The controls on a page of their own: one control of one kind in one state and one theme, for a headless run. The tests of
//! the crate keep an element tree golden of every state of every control, and `meldframe-snap --kit <scene>` renders the same
//! scene to a tree dump and a PNG (E8.3.11), so that an agent reads the same dump the golden holds.
//!
//! A scene names a control, a theme and a state of the six of `/?states`: default, hover, pressed, focus, disabled and selected.
//! Hover, pressed and focus are the forced states of the kit (`State`), so a scene needs no pointer; a state a control has no
//! meaning for (a field is never selected) is not a scene.

use crate::bound::{self, Colour, Theme, colour, size, space};
use crate::controls::{Button, Field, IconButton, State, Switch, Variant};
use rune::{AppSpec, Cx, El, Env, Runtime, TextEdit, col, el};
use serde_json::{Value, json};
use std::cell::Cell;
use std::path::Path;

/// The size of the page of a scene, in points.
pub const WINDOW: (f32, f32) = (360.0, 150.0);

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
    /// Four controls in a row, enabled and disabled, in the order Tab visits them (keyboard tests).
    Strip,
}

impl Kind {
    /// Every control of the goldens, in a stable order.
    pub const ALL: [Kind; 9] = [
        Kind::Primary,
        Kind::Secondary,
        Kind::Destructive,
        Kind::Ghost,
        Kind::Toggle,
        Kind::Icon,
        Kind::Field,
        Kind::FieldError,
        Kind::Switch,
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
    /// What the controls reported, in order: `press:<key>`, `toggle`, `commit:<text>` and `cancel`.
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
            log: Vec::new(),
        }
    }

    fn forced(&self) -> State {
        match self.six {
            Six::Hover => State::Hover,
            Six::Pressed => State::Pressed,
            Six::Focus => State::Focus,
            Six::Disabled => State::Disabled,
            Six::Default | Six::Selected => State::Rest,
        }
    }
}

fn press(key: &'static str) -> impl Fn(&mut Gallery) + 'static {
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

fn switch(key: &'static str, on: bool, state: State) -> Switch {
    Switch::new(key, "Clip content", on)
        .state(state)
        .on_toggle(|g: &mut Gallery| {
            g.on = !g.on;
            g.log.push("toggle".into());
        })
}

/// The view of a page: the control of the scene on the canvas colour, a step of space in.
pub fn view(g: &Gallery, _: &mut Cx<Gallery>) -> El {
    let k = bound::kit(g.theme);
    let state = g.forced();
    let selected = g.six == Six::Selected;
    let body = match g.kind {
        Kind::Primary => Button::new("subject", "Save")
            .variant(Variant::Primary)
            .state(state)
            .on_press(press("subject"))
            .build(&k),
        Kind::Secondary => Button::new("subject", "Cancel")
            .state(state)
            .on_press(press("subject"))
            .build(&k),
        Kind::Destructive => Button::new("subject", "Revoke")
            .variant(Variant::Destructive)
            .state(state)
            .on_press(press("subject"))
            .build(&k),
        Kind::Ghost => Button::new("subject", "Reset")
            .variant(Variant::Ghost)
            .state(state)
            .on_press(press("subject"))
            .build(&k),
        Kind::Toggle => Button::new("subject", "Snap to grid")
            .toggle(selected)
            .state(state)
            .on_press(press("subject"))
            .build(&k),
        Kind::Icon => IconButton::new("subject", "Search layers", k.glyph.search)
            .pressed(selected)
            .state(state)
            .on_press(press("subject"))
            .build(&k),
        Kind::Field => field(g, "subject", "Width", None).build(&k),
        Kind::FieldError => {
            field(g, "subject", "Width", Some("Enter a number from 1 to 4096")).build(&k)
        }
        Kind::Switch => switch("subject", g.on, state).build(&k),
        Kind::Strip => el_strip(g, &k),
    };
    col()
        .key("page")
        .w_full()
        .h_full()
        .fill(colour(g.theme, Colour::Canvas))
        .padding(space::S4)
        .items_start()
        .child(el().w(size::SIDEBAR).child(body))
}

/// A button, a disabled button, a switch and a field: the order Tab visits is the order of the tree, and the disabled one is not
/// visited.
fn el_strip(g: &Gallery, k: &rune_kit::Kit) -> El {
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

/// The page headless at scale 1 with its first frames run.
pub fn runtime(g: Gallery) -> Runtime<Gallery> {
    rune::text::set_system_fonts(false);
    let env = Env::new(g.theme == Theme::Dark, 1.0);
    let mut rt = Runtime::new(g, view, WINDOW, env);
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
        "window": [WINDOW.0, WINDOW.1],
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
    let (w, h) = WINDOW;
    let argv = [
        "--snap".to_owned(),
        out.display().to_string(),
        "--size".to_owned(),
        format!("{}x{}", w as u32, h as u32),
        "--scale".to_owned(),
        "1".to_owned(),
    ];
    rune::App::new(AppSpec::new("Meldframe kit", WINDOW, init, view))
        .args(argv)
        .try_run()
        .map_err(|e| format!("{e:?}"))
}
