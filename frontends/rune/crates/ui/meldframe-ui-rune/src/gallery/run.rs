//! Running a scene: the headless runtime, the dump of its tree, a scene by name, and the render to a PNG.

use super::scenes::view;
use super::{Gallery, Kind, Six};
use crate::bound::Theme;
use rune::{AppSpec, Env, Runtime};
use serde_json::{Value, json};
use std::cell::Cell;
use std::path::Path;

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

/// The page of any headless runtime as stable JSON (the Activity panel's goldens use it too), format `meldframe-kit/1`: the window and one object for each element (`path`, `key`, `role`, `label`,
/// `description`, `text`, `rect` as x, y, width and height in points, `fill`, `border` and `ink` as hex or null, `radius`,
/// `opacity`, `focusable`, `inert`, `parent`), the keys sorted and the numbers rounded to hundredths. The accessibility tree
/// is the `a11y` list: role, name, description, whether it is disabled and its checked state.
pub fn dump_of<S: 'static>(rt: &Runtime<S>) -> Value {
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

/// [`dump_of`] under the name the tests of the panels call it by: it takes the runtime of any state, a page of the gallery or a
/// panel's own.
pub fn dump<S: 'static>(rt: &Runtime<S>) -> Value {
    dump_of(rt)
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
        .chain([Kind::Strip, Kind::Handoff])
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

/// A page of another crate rendered to the PNG `out` as [`snap`] renders a scene: `spec` is its app spec (its first state comes
/// from `spec.init`, a plain function, so the page to start from is handed over through a thread local of the caller's).
pub fn snap_spec<S: 'static>(spec: AppSpec<S>, out: &Path) -> Result<(), String> {
    rune::text::set_system_fonts(false);
    let (w, h) = spec.size;
    let argv = [
        "--snap".to_owned(),
        out.display().to_string(),
        "--size".to_owned(),
        format!("{}x{}", w as u32, h as u32),
        "--scale".to_owned(),
        "1".to_owned(),
    ];
    rune::App::new(spec)
        .args(argv)
        .try_run()
        .map_err(|e| format!("{e:?}"))
}
