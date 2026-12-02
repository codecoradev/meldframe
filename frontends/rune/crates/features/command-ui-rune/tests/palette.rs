//! The command palette (E8.3.10), headless, with real key events and pointer presses through Rune's runtime: the arrows skip a row
//! that cannot run and wrap and the row they reach is in view, Enter runs the highlighted row, Escape and a press on the scrim close
//! it, Tab stays in it, the pointer highlights and runs a row, the focus goes into the field and back to the opener (also when the
//! entry opens the shortcut sheet), and Control or Command and K is left to the window. What it lists and how it looks is in
//! `tests/palette_look.rs`.

#[allow(dead_code)]
mod common;
use common::*;
use rune::{Key, Mods, Runtime};

#[test]
fn the_arrows_move_over_the_rows_that_can_run_skip_the_others_and_wrap() {
    let mut rt = opened(false);
    let all = rt.state.app.palette("", false);
    assert!(
        all.iter().any(|e| !e.enabled),
        "some entry cannot run in an empty file"
    );
    let order = runnable(&rt);
    assert_eq!(highlighted(&rt), Some(order[0].clone()));
    for want in &order[1..] {
        press(&mut rt, Key::Down);
        assert_eq!(highlighted(&rt).as_ref(), Some(want));
    }
    press(&mut rt, Key::Down);
    assert_eq!(
        highlighted(&rt),
        Some(order[0].clone()),
        "Down wraps to the first"
    );
    press(&mut rt, Key::Up);
    assert_eq!(
        highlighted(&rt).as_ref(),
        order.last(),
        "Up wraps to the last that can run"
    );
    assert!(
        rt.state.log.is_empty(),
        "the arrows were the field's: {:?}",
        rt.state.log
    );
}

#[test]
fn the_row_the_arrows_reach_is_scrolled_into_view() {
    let mut rt = opened(false);
    press(&mut rt, Key::Up);
    let id = highlighted(&rt).expect("a row is highlighted");
    let row = rect_of(&rt, &format!("option-{id}"));
    let list = rect_of(&rt, "palette-list");
    assert!(
        row[1] >= list[1] - 0.5 && row[1] + row[3] <= list[1] + list[3] + 0.5,
        "{id} at {row:?} is outside the list at {list:?}"
    );
}

#[test]
fn enter_runs_the_highlighted_entry_closes_the_palette_and_the_focus_goes_back_to_the_opener() {
    let mut rt = opened(false);
    press(&mut rt, Key::Down);
    let want = runnable(&rt)[1].clone();
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.log, vec![format!("run {want}")]);
    assert!(!rt.state.open);
    assert_eq!(focused(&rt).as_deref(), Some("opener"));
}

#[test]
fn enter_with_nothing_listed_or_with_a_row_that_cannot_run_does_nothing_and_the_palette_stays() {
    let mut rt = opened(false);
    type_text(&mut rt, "xyzzy");
    assert!(listed(&rt).is_empty());
    assert!(texts(&rt).contains(&"Nothing matches.".to_owned()));
    assert!(texts(&rt).contains(&"No results".to_owned()));
    press(&mut rt, Key::Enter);
    assert!(
        rt.state.open,
        "Enter with nothing listed keeps the palette open"
    );
    assert!(
        !rt.state.log.iter().any(|l| l.starts_with("run ")),
        "{:?}",
        rt.state.log
    );
    let mut rt = opened(false);
    type_text(&mut rt, "redo");
    let redo = rt.state.app.palette("redo", false);
    assert!(
        redo.iter().all(|e| !e.enabled),
        "redo cannot run in an empty file"
    );
    assert_eq!(highlighted(&rt), None, "no row can be highlighted");
    press(&mut rt, Key::Enter);
    assert!(rt.state.open);
    assert!(
        !rt.state.log.iter().any(|l| l.starts_with("run ")),
        "{:?}",
        rt.state.log
    );
}

#[test]
fn escape_and_a_press_on_the_scrim_close_it_and_give_the_focus_back() {
    for how in ["escape", "scrim"] {
        let mut rt = opened(false);
        if how == "escape" {
            press(&mut rt, Key::Escape);
        } else {
            let at = rect_of(&rt, "palette-scrim");
            rt.pointer_down(at[0] + 4.0, at[1] + at[3] - 4.0);
            rt.pointer_up(at[0] + 4.0, at[1] + at[3] - 4.0);
            rt.frame(0.0);
            rt.frame(0.0);
        }
        assert_eq!(rt.state.log, vec!["close".to_owned()], "{how}");
        assert!(!rt.state.open, "{how}");
        assert_eq!(focused(&rt).as_deref(), Some("opener"), "{how}");
    }
}

#[test]
fn tab_stays_in_the_palette_while_it_is_open() {
    let mut rt = opened(false);
    for _ in 0..3 {
        press(&mut rt, Key::Tab);
        assert_eq!(
            focused(&rt).as_deref(),
            Some("input"),
            "nothing else takes the focus"
        );
    }
}

#[test]
fn control_or_command_and_k_is_not_the_fields_and_reaches_the_window() {
    for mac in [false, true] {
        let mut rt = opened(mac);
        type_text(&mut rt, "fr");
        press_mods(
            &mut rt,
            Key::Command('k'),
            Mods {
                cmd: true,
                ctrl: !mac,
                logo: mac,
                ..Mods::default()
            },
        );
        assert_eq!(rt.state.query.text, "fr", "the key typed nothing");
        assert_eq!(
            rt.state.log.last().map(String::as_str),
            Some("window Command('k') cmd=true"),
            "mac={mac}: {:?}",
            rt.state.log
        );
    }
}

#[test]
fn the_pointer_over_a_row_that_can_run_highlights_it_and_a_press_runs_it_without_taking_the_focus()
{
    let mut rt = opened(false);
    let order = runnable(&rt);
    let target = order[2].clone();
    let at = rect_of(&rt, &format!("option-{target}"));
    let (x, y) = (at[0] + at[2] / 2.0, at[1] + at[3] / 2.0);
    rt.pointer_move(x, y);
    rt.frame(0.0);
    rt.frame(0.0);
    assert_eq!(highlighted(&rt), Some(target.clone()));
    assert_eq!(focused(&rt).as_deref(), Some("input"));
    typed_forgets_the_pointer(&mut rt, &order[0]);
}

#[test]
fn the_pointer_over_a_row_that_cannot_run_leaves_the_highlight_where_it_was() {
    let mut rt = opened(false);
    let first = highlighted(&rt);
    let dead = rt
        .state
        .app
        .palette("", false)
        .into_iter()
        .find(|e| !e.enabled)
        .unwrap()
        .id;
    let at = rect_of(&rt, &format!("option-{dead}"));
    rt.pointer_move(at[0] + at[2] / 2.0, at[1] + at[3] / 2.0);
    rt.frame(0.0);
    rt.frame(0.0);
    assert_eq!(highlighted(&rt), first);
}

fn typed_forgets_the_pointer(rt: &mut Runtime<Page>, first: &str) {
    press(rt, Key::Text("z".into()));
    press(rt, Key::Backspace);
    assert_eq!(rt.state.picked, None);
    assert_eq!(
        highlighted(rt).as_deref(),
        Some(first),
        "the highlight starts again on the first row"
    );
}

#[test]
fn a_press_on_a_row_runs_it_and_a_press_on_a_row_that_cannot_run_does_nothing() {
    let mut rt = opened(false);
    let all = rt.state.app.palette("", false);
    let dead = all.iter().find(|e| !e.enabled).unwrap().id.clone();
    let at = rect_of(&rt, &format!("option-{dead}"));
    rt.pointer_down(at[0] + at[2] / 2.0, at[1] + at[3] / 2.0);
    rt.pointer_up(at[0] + at[2] / 2.0, at[1] + at[3] / 2.0);
    rt.frame(0.0);
    assert!(
        rt.state.open && rt.state.log.is_empty(),
        "{:?}",
        rt.state.log
    );
    assert_eq!(
        focused(&rt).as_deref(),
        Some("input"),
        "the field keeps the focus"
    );
    let live = runnable(&rt)[3].clone();
    let at = rect_of(&rt, &format!("option-{live}"));
    rt.pointer_down(at[0] + at[2] / 2.0, at[1] + at[3] / 2.0);
    rt.pointer_up(at[0] + at[2] / 2.0, at[1] + at[3] / 2.0);
    rt.frame(0.0);
    rt.frame(0.0);
    assert_eq!(rt.state.log, vec![format!("run {live}")]);
    assert!(!rt.state.open);
}

#[test]
fn an_entry_that_opens_the_shortcut_sheet_hands_the_focus_on_and_it_ends_where_the_palette_was_opened_from()
 {
    let mut rt = opened(false);
    type_text(&mut rt, "shortcuts");
    assert_eq!(highlighted(&rt).as_deref(), Some("shortcuts"));
    press(&mut rt, Key::Enter);
    assert!(rt.state.sheet && !rt.state.open);
    assert_eq!(
        focused(&rt).as_deref(),
        Some("sheet-close"),
        "the focus is in the sheet"
    );
    press(&mut rt, Key::Escape);
    assert!(!rt.state.sheet);
    assert_eq!(
        focused(&rt).as_deref(),
        Some("opener"),
        "the focus returns from the sheet to where the palette was opened"
    );
}
