//! What the palette tests share: a page with an opener button, the palette and the shortcut sheet on the app layer's data, run in a
//! headless window (`AppSpec` with an `on_key`, so what no control took is logged as the window's), and the helpers that press keys
//! and read the tree. `press`, `press_mods`, `focused` and `texts` take the runtime of any page, so the sheet's own tests use them too.

use command_ui_rune::{Handlers, Palette, Sheet};
use meldframe_app::keys::sheet::sheet;
use meldframe_app::palette::Entry;
use meldframe_app::{App, PaletteRun};
use meldframe_ui_rune::bound::{self, Theme};
use meldframe_ui_rune::controls::{Button, mount};
use rune::{AppSpec, Cx, El, Env, Key, KeyEvent, Mods, Runtime, TextEdit, row};
use serde_json::Value;
use std::cell::RefCell;

/// The page: an opener button, the palette when it is open and the shortcut sheet.
pub struct Page {
    pub theme: Theme,
    pub mac: bool,
    pub app: App,
    pub open: bool,
    pub sheet: bool,
    pub query: TextEdit,
    pub picked: Option<String>,
    /// Entries to list instead of the app layer's, for the long label.
    pub fixed: Option<Vec<Entry>>,
    /// What the shell was asked to do, in order.
    pub log: Vec<String>,
}

pub type Make = (Theme, bool, bool, Option<Vec<Entry>>);

thread_local! {
    static MAKE: RefCell<Option<Make>> = const { RefCell::new(None) };
}

pub fn init() -> Page {
    let (theme, mac, open, fixed) = MAKE.with(|m| m.borrow().clone()).expect("a page was set");
    Page {
        theme,
        mac,
        app: App::new("user:test", "test", 1, Vec::new(), 0).expect("an empty file loads"),
        open,
        sheet: false,
        query: TextEdit::default(),
        picked: None,
        fixed,
        log: Vec::new(),
    }
}

pub fn entries(p: &Page) -> Vec<Entry> {
    p.fixed
        .clone()
        .unwrap_or_else(|| p.app.palette(&p.query.text, p.mac))
}

pub const HANDLERS: Handlers<Page> = Handlers {
    edit: |p| &mut p.query,
    typed: |p| p.picked = None,
    pick: |p, id| p.picked = Some(id.to_owned()),
    run: |p, id| {
        p.log.push(format!("run {id}"));
        p.open = false;
        // The shortcut sheet opens as the entry runs, as the shell does for an entry that opens a dialog.
        p.sheet = p
            .app
            .palette("", p.mac)
            .iter()
            .any(|e| e.id == id && e.run == PaletteRun::Help);
    },
    close: |p| {
        p.log.push("close".into());
        p.open = false;
    },
};

pub fn view(p: &Page, cx: &mut Cx<Page>) -> El {
    let k = bound::shared_kit(p.theme);
    let mut layer = Vec::new();
    let opener = Button::new("opener", "Commands")
        .on_press(|p: &mut Page| {
            p.open = true;
            p.query = TextEdit::default();
            p.picked = None;
        })
        .build(&k);
    if p.open {
        let shown = entries(p);
        Palette::new(&shown, &p.query, p.picked.as_deref()).build(&k, &mut layer, HANDLERS);
    }
    if p.sheet {
        Sheet::new(&sheet(p.mac, true)).build(&k, &mut layer, |p: &mut Page| p.sheet = false);
    }
    mount(cx, &k, row().padding(16.0).child(opener), layer)
}

pub fn spec() -> AppSpec<Page> {
    AppSpec {
        // The keys that nothing in the page took: what the window would hear.
        on_key: Some(|p: &mut Page, ev: &KeyEvent, _| {
            p.log
                .push(format!("window {:?} cmd={}", ev.key, ev.mods.cmd));
            false
        }),
        ..AppSpec::new("palette", (640.0, 640.0), init, view)
    }
}

pub fn page_with(theme: Theme, mac: bool, open: bool, fixed: Option<Vec<Entry>>) -> Runtime<Page> {
    rune::text::set_system_fonts(false);
    MAKE.with(|m| *m.borrow_mut() = Some((theme, mac, open, fixed)));
    let mut rt = rune::App::new(spec())
        .headless_runtime((640.0, 640.0), Env::new(theme == Theme::Dark, 1.0));
    for _ in 0..4 {
        rt.frame(0.0);
    }
    rt
}

pub fn page(theme: Theme, mac: bool, open: bool) -> Runtime<Page> {
    page_with(theme, mac, open, None)
}

pub fn press_mods<S: 'static>(rt: &mut Runtime<S>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(0.0);
    rt.frame(0.0);
}

pub fn press<S: 'static>(rt: &mut Runtime<S>, key: Key) {
    press_mods(rt, key, Mods::default());
}

pub fn type_text(rt: &mut Runtime<Page>, text: &str) {
    for ch in text.chars() {
        press(rt, Key::Text(ch.to_string()));
    }
}

pub fn focused<S: 'static>(rt: &Runtime<S>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

pub fn rect_of(rt: &Runtime<Page>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no element {key}"))
        .rect
}

/// The ids of the rows listed, top to bottom.
pub fn listed(rt: &Runtime<Page>) -> Vec<String> {
    let mut rows: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| e.role == "option")
        .collect();
    rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    rows.into_iter()
        .filter_map(|e| e.key)
        .map(|k| k.trim_start_matches("option-").to_owned())
        .collect()
}

/// The id of the row the field names as its active descendant, which is the row drawn highlighted.
pub fn highlighted(rt: &Runtime<Page>) -> Option<String> {
    let tree = rt.accessibility_json();
    let mut found = None;
    walk(&tree, &mut |n| {
        if let Some(active) = n.get("active_descendant").or(n.get("activeDescendant")) {
            found = active
                .as_str()
                .map(|s| s.trim_start_matches("option-").to_owned());
        }
    });
    found
}

pub fn walk(v: &Value, f: &mut impl FnMut(&Value)) {
    f(v);
    match v {
        Value::Array(a) => a.iter().for_each(|x| walk(x, f)),
        Value::Object(o) => o.values().for_each(|x| walk(x, f)),
        _ => {}
    }
}

pub fn opened(mac: bool) -> Runtime<Page> {
    let mut rt = page(Theme::Dark, mac, false);
    press(&mut rt, Key::Tab);
    assert_eq!(focused(&rt).as_deref(), Some("opener"));
    press(&mut rt, Key::Enter);
    assert!(rt.state.open, "Enter on the opener opens the palette");
    rt.state.log.clear();
    // The card fades in when it is mounted; a press lands on it once it is shown.
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

pub fn texts<S: 'static>(rt: &Runtime<S>) -> Vec<String> {
    rt.elements().into_iter().filter_map(|e| e.text).collect()
}

/// The ids of the rows that can run, in the order of the list, worked out here from the entries and nothing else.
pub fn runnable(rt: &Runtime<Page>) -> Vec<String> {
    rt.state
        .app
        .palette("", false)
        .into_iter()
        .filter(|e| e.enabled)
        .map(|e| e.id)
        .collect()
}

pub fn golden(name: &str, value: &Value) {
    let mut text = serde_json::to_string_pretty(value).expect("json");
    text.push('\n');
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("MELDFRAME_UPDATE_GOLDEN").is_some() {
        std::fs::write(&file, &text).expect("the golden is written");
        return;
    }
    let want = std::fs::read_to_string(&file).unwrap_or_else(|e| {
        panic!(
            "{}: {e}; MELDFRAME_UPDATE_GOLDEN=1 writes it",
            file.display()
        )
    });
    assert!(
        want == text,
        "{name} differs from its golden; MELDFRAME_UPDATE_GOLDEN=1 writes it"
    );
}
