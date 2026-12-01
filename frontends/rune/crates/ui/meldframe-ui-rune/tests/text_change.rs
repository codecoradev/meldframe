//! What a text control reports as the text changes (E8.3.5, for the Variables panel's search and name forms and its Import field),
//! headless: a `Field` that asks for `on_change` hears each change before its commit and one that does not asks hears nothing more
//! than it did, a `TextArea` keeps a line break in its text, has no commit and reports the changes, and both are named and focusable.

use meldframe_ui_rune::bound::{self, Theme};
use meldframe_ui_rune::controls::Field;
use meldframe_ui_rune::gallery::{Gallery, Kind, Six, runtime};
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, TextEdit, col};

/// A page with one field of the kit, the shell's edit of it, what the app layer shows and what the field reported.
struct Page {
    edit: TextEdit,
    value: String,
    changes: bool,
    log: Vec<String>,
}

fn page(p: &Page, _: &mut Cx<Page>) -> El {
    let k = bound::kit(Theme::Dark);
    let mut f =
        Field::new("f", "Search", p.value.clone(), &p.edit).on_edit(|p: &mut Page| &mut p.edit);
    if p.changes {
        f = f.on_change(|p: &mut Page, _| p.log.push(format!("change:{}", p.edit.text)));
    }
    let f = f
        .on_commit(|p: &mut Page, _| p.log.push(format!("commit:{}", p.edit.text)))
        .on_cancel(|p: &mut Page, _| p.log.push("cancel".into()))
        .build(&k);
    col().child(f)
}

fn field(changes: bool) -> Runtime<Page> {
    rune::text::set_system_fonts(false);
    let p = Page {
        edit: TextEdit::new(""),
        value: String::new(),
        changes,
        log: Vec::new(),
    };
    let mut rt = Runtime::new(p, page, (320.0, 120.0), Env::new(true, 1.0));
    for _ in 0..4 {
        rt.frame(0.0);
    }
    rt
}

fn key<S>(rt: &mut Runtime<S>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(0.0);
}

fn focus_input<S>(rt: &mut Runtime<S>) {
    let (x, y) = rt.find("input").expect("the editor");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
}

#[test]
fn a_field_that_asks_for_changes_hears_each_one_before_its_commit() {
    let mut rt = field(true);
    focus_input(&mut rt);
    key(&mut rt, Key::Text("a".into()));
    key(&mut rt, Key::Text("b".into()));
    assert_eq!(rt.state.log, ["change:a", "change:ab"]);
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.log, ["change:a", "change:ab", "commit:ab"]);
}

#[test]
fn a_field_that_does_not_ask_hears_no_change_and_commits_as_before() {
    let mut rt = field(false);
    focus_input(&mut rt);
    key(&mut rt, Key::Text("a".into()));
    key(&mut rt, Key::Text("b".into()));
    assert!(rt.state.log.is_empty(), "no keystroke is reported");
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.log, ["commit:ab"]);
}

fn area() -> Runtime<Gallery> {
    runtime(Gallery::new(Kind::TextArea, Six::Default, Theme::Dark))
}

/// Select all of the editor and type over it, as a person does (the pointer focuses it first).
fn type_over(rt: &mut Runtime<Gallery>, text: &str) {
    rt.key(KeyEvent {
        key: Key::Command('a'),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    });
    rt.frame(0.0);
    key(rt, Key::Text(text.into()));
}

#[test]
fn a_text_area_keeps_a_line_break_in_its_text_and_reports_each_change() {
    let mut rt = area();
    focus_input(&mut rt);
    assert_eq!(
        rt.state.edit.text, ":root {\n  --radius: 8px;\n}",
        "the scene's text, three lines"
    );
    type_over(&mut rt, "x");
    // The headless runtime inserts nothing for `Key::Enter` in an editor (the line break of a real keyboard is the text the window
    // system hands over), so the break is typed as text here.
    key(&mut rt, Key::Text("\n".into()));
    key(&mut rt, Key::Text("y".into()));
    assert_eq!(rt.state.edit.text, "x\ny");
    assert_eq!(
        rt.state.log,
        ["change:x", "change:x\n", "change:x\ny"],
        "each change once, and nothing else: the field has no commit"
    );
}

#[test]
fn a_text_area_has_its_label_as_a_name_the_height_of_its_rows_and_is_not_focusable_when_disabled() {
    let rt = area();
    let tree = rt.accessibility_json().to_string();
    assert!(tree.contains("\"name\":\"CSS to import\""), "{tree}");
    let find = |rt: &Runtime<Gallery>, key: &str| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("no element {key}"))
    };
    // Four rows of the line height and the padding are taller than the kit's floor of 80 points, so the rows set the height.
    let height = find(&rt, "box").rect[3];
    assert!(height > 80.0, "four rows: {height}");
    assert!(find(&rt, "input").focusable);
    let off = runtime(Gallery::new(Kind::TextArea, Six::Disabled, Theme::Dark));
    assert!(!find(&off, "input").focusable);
}

/// The tree of a page with one field that has its label hidden or shown.
fn labelled(hidden: bool) -> Runtime<()> {
    thread_local! {
        static HIDDEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    fn page(_: &(), _: &mut Cx<()>) -> El {
        let k = bound::kit(Theme::Dark);
        let f = Field::new("f", "Search variables", "", &TextEdit::new(""));
        col().child(if HIDDEN.get() { f.label_hidden() } else { f }.build(&k))
    }
    HIDDEN.set(hidden);
    rune::text::set_system_fonts(false);
    let mut rt = Runtime::new((), page, (320.0, 120.0), Env::new(true, 1.0));
    for _ in 0..4 {
        rt.frame(0.0);
    }
    rt
}

#[test]
fn a_hidden_label_is_not_drawn_and_is_still_the_name_of_the_field() {
    let (shown, hidden) = (labelled(false), labelled(true));
    let drawn = |rt: &Runtime<()>| {
        rt.elements()
            .into_iter()
            .filter(|e| e.text.as_deref() == Some("Search variables"))
            .count()
    };
    assert_eq!(drawn(&shown), 1, "the label is drawn above the field");
    assert_eq!(drawn(&hidden), 0, "and not when it is hidden");
    for rt in [&shown, &hidden] {
        let tree = rt.accessibility_json().to_string();
        assert!(tree.contains("\"name\":\"Search variables\""), "{tree}");
    }
    let height = |rt: &Runtime<()>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("f"))
            .expect("the field")
            .rect[3]
    };
    assert!(
        height(&hidden) < height(&shown),
        "the row is shorter without the label"
    );
}
