//! The tooltip (E8.3.1), headless: it appears on the pointer resting on its trigger after the web client's delay (400 ms) and not
//! before, a neighbour opens at once within the skip window (300 ms) of the last one hiding, the keyboard focusing the trigger shows
//! it at once, Escape and the pointer leaving hide it, it says the label and the shortcut, and it is never a standing element.
//! How it is drawn is in `tests/pixels.rs`.

use meldframe_ui_rune::bound::Theme;
use meldframe_ui_rune::gallery::{Gallery, Kind, Six, runtime};
use rune::{Key, KeyEvent, Mods, Runtime};

fn tips() -> Runtime<Gallery> {
    runtime(Gallery::new(Kind::Tooltip, Six::Default, Theme::Dark))
}

/// Run `seconds` of frames at 60 a second.
fn wait(rt: &mut Runtime<Gallery>, seconds: f64) {
    for _ in 0..(seconds * 60.0).round() as usize {
        rt.frame(1.0 / 60.0);
    }
}

/// Run `millis` milliseconds in frames of 5, so that a timing can be probed to a few milliseconds.
fn wait_ms(rt: &mut Runtime<Gallery>, millis: u32) {
    for _ in 0..millis / 5 {
        rt.frame(0.005);
    }
}

fn shown(rt: &Runtime<Gallery>) -> Option<String> {
    rt.help_tooltip().map(|(text, _)| text.to_owned())
}

fn at(rt: &Runtime<Gallery>, key: &str) -> (f32, f32) {
    rt.find(key).unwrap_or_else(|| panic!("no element {key}"))
}

#[test]
fn it_waits_for_the_delay_and_is_not_a_standing_element() {
    let mut rt = tips();
    assert_eq!(shown(&rt), None, "nothing shows at rest");
    let (x, y) = at(&rt, "first");
    rt.pointer_move(x, y);
    wait_ms(&mut rt, 390);
    assert_eq!(shown(&rt), None, "not before 400 ms");
    wait_ms(&mut rt, 20);
    assert!(shown(&rt).is_some(), "after 400 ms it shows");
}

#[test]
fn it_says_the_label_and_the_shortcut_and_a_trigger_without_one_says_the_label_alone() {
    let mut rt = tips();
    let (x, y) = at(&rt, "first");
    rt.pointer_move(x, y);
    wait(&mut rt, 0.6);
    let text = shown(&rt).expect("a tooltip");
    assert!(text.starts_with("Search layers"), "{text}");
    assert!(
        text.contains('K'),
        "the shortcut Command K is in it: {text}"
    );
    let (x, y) = at(&rt, "second");
    rt.pointer_move(x, y);
    wait(&mut rt, 0.6);
    assert_eq!(shown(&rt).as_deref(), Some("Panels"));
}

#[test]
fn the_pointer_leaving_and_escape_hide_it() {
    let mut rt = tips();
    let (x, y) = at(&rt, "first");
    rt.pointer_move(x, y);
    wait(&mut rt, 0.6);
    assert!(shown(&rt).is_some());
    rt.pointer_leave();
    wait(&mut rt, 0.3);
    assert_eq!(shown(&rt), None, "leaving hides it");
    rt.pointer_move(x, y);
    wait(&mut rt, 0.6);
    assert!(shown(&rt).is_some());
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    wait(&mut rt, 0.2);
    assert_eq!(shown(&rt), None, "Escape hides it until the pointer leaves");
}

/// The first tooltip is shown, the pointer leaves (a tooltip hides), `gap_ms` later it rests on the neighbour for 20 ms.
fn neighbour_after(gap_ms: u32) -> Option<String> {
    let mut rt = tips();
    let (x1, y1) = at(&rt, "first");
    let (x2, y2) = at(&rt, "second");
    rt.pointer_move(x1, y1);
    wait_ms(&mut rt, 600);
    assert!(shown(&rt).is_some());
    rt.pointer_leave();
    wait_ms(&mut rt, gap_ms);
    rt.pointer_move(x2, y2);
    wait_ms(&mut rt, 20);
    shown(&rt)
}

#[test]
fn a_neighbour_opens_at_once_within_the_skip_window_and_after_the_delay_when_it_is_past() {
    assert_eq!(
        neighbour_after(0).as_deref(),
        Some("Panels"),
        "at once when the first has just hidden"
    );
    assert_eq!(
        neighbour_after(280).as_deref(),
        Some("Panels"),
        "still at once 280 ms after the last one hid"
    );
    assert_eq!(
        neighbour_after(320),
        None,
        "past 300 ms it waits the whole delay again"
    );
}

#[test]
fn the_keyboard_focusing_the_trigger_shows_it_at_once() {
    let mut rt = tips();
    rt.key(KeyEvent {
        key: Key::Tab,
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    let text = shown(&rt).expect("shown on focus, with no wait");
    assert!(text.starts_with("Search layers"), "{text}");
}
