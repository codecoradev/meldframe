//! What a page that has several popovers needs of the kit's popover (E8.3.12, found by the parity rows of the bind picker): a key of its
//! own for each, so that the focus goes back to the button that opened it; the web copy's placement (`end_aligned` and `gutter`:
//! under the button, the end edge on the button's, 8 points away); and the focus kept inside the open surface (`trapped`). The
//! defaults stay as they were: 4 points under the trigger, the start edge on the trigger's, Tab free to leave.

use meldframe_ui_rune::bound::{Theme, shared_kit};
use meldframe_ui_rune::controls::{Button, Popover, mount};
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, el, row};

/// Which popover is open, and how each of the two is made.
#[derive(Default)]
struct Page {
    open: Option<&'static str>,
    placed: bool,
    trapped: bool,
}

fn popover(p: &Page, cx_kit: &rune_kit::Kit, layer: &mut Vec<El>, key: &'static str) -> El {
    let inside: &'static str = match key {
        "first" => "first-inside",
        "second" => "second-inside",
        _ => "third-inside",
    };
    let trigger = Button::new(key, key)
        .on_press(move |p: &mut Page| p.open = Some(key))
        .build(cx_kit);
    let mut pop = Popover::new(format!("pop-{key}"), trigger)
        .title(key)
        .child(Button::new(inside, "Inside").build(cx_kit))
        .open(p.open == Some(key))
        .on_close(|p: &mut Page| p.open = None);
    if p.placed {
        pop = pop.end_aligned().gutter(8.0);
    }
    if p.trapped {
        pop = pop.trapped();
    }
    pop.build(cx_kit, layer)
}

fn page(p: &Page, cx: &mut Cx<Page>) -> El {
    let kit = shared_kit(Theme::Dark);
    let mut layer = Vec::new();
    let a = popover(p, &kit, &mut layer, "first");
    let b = popover(p, &kit, &mut layer, "second");
    let c = popover(p, &kit, &mut layer, "third");
    let after = Button::new("after", "After").build(&kit);
    mount(
        cx,
        &kit,
        // The spacer leaves room to the left of the triggers, where an end aligned surface reaches (a surface is kept inside the window).
        row()
            .gap(40.0)
            .items_start()
            .child(el().w(300.0))
            .child(a)
            .child(b)
            .child(c)
            .child(after),
        layer,
    )
}

fn window(placed: bool, trapped: bool) -> Runtime<Page> {
    let mut rt = Runtime::new(
        Page {
            open: None,
            placed,
            trapped,
        },
        page,
        (900.0, 400.0),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);
    rt
}

fn press(rt: &mut Runtime<Page>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(0.0);
    rt.frame(0.0);
}

fn click(rt: &mut Runtime<Page>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..4 {
        rt.frame(0.0);
    }
    rt.settle_all();
    rt.frame(0.0);
}

fn focused(rt: &Runtime<Page>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn rect(rt: &Runtime<Page>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no element {key}"))
        .rect
}

#[test]
fn each_of_several_popovers_gives_the_focus_back_to_its_own_trigger() {
    for opener in ["first", "second", "third"] {
        let mut rt = window(false, false);
        click(&mut rt, opener);
        assert_eq!(rt.state.open, Some(opener));
        press(&mut rt, Key::Escape);
        assert_eq!(rt.state.open, None);
        assert_eq!(focused(&rt).as_deref(), Some(opener), "{opener}");
    }
}

#[test]
fn a_popover_is_4_points_under_its_trigger_with_its_start_edge_on_the_triggers_until_it_is_told_otherwise()
 {
    let mut rt = window(false, false);
    click(&mut rt, "second");
    let (t, s) = (rect(&rt, "second"), rect(&rt, "pop-second-content"));
    assert!((s[1] - (t[1] + t[3]) - 4.0).abs() <= 0.5, "{t:?} {s:?}");
    assert!((s[0] - t[0]).abs() <= 0.5, "{t:?} {s:?}");
}

#[test]
fn end_aligned_and_gutter_place_it_8_points_under_with_its_end_edge_on_the_triggers() {
    for opener in ["first", "second", "third"] {
        let mut rt = window(true, false);
        click(&mut rt, opener);
        let (t, s) = (
            rect(&rt, opener),
            rect(&rt, &format!("pop-{opener}-content")),
        );
        assert!(
            (s[1] - (t[1] + t[3]) - 8.0).abs() <= 0.5,
            "{opener} {t:?} {s:?}"
        );
        assert!(
            ((s[0] + s[2]) - (t[0] + t[2])).abs() <= 0.5,
            "{opener} {t:?} {s:?}"
        );
    }
}

#[test]
fn tab_leaves_an_open_popover_for_the_page_unless_it_is_trapped_and_then_it_goes_round() {
    let mut free = window(false, false);
    click(&mut free, "first");
    let mut left = false;
    for _ in 0..4 {
        press(&mut free, Key::Tab);
        left |= focused(&free).as_deref() == Some("second");
    }
    assert!(left, "the page after the popover takes the focus");

    let mut rt = window(false, true);
    click(&mut rt, "first");
    let mut seen = Vec::new();
    for _ in 0..6 {
        press(&mut rt, Key::Tab);
        assert_eq!(rt.state.open, Some("first"), "still open");
        seen.push(focused(&rt).unwrap_or_default());
    }
    assert!(
        seen.iter().all(|k| k == "first-inside" || k == "close"),
        "{seen:?}"
    );
    assert!(seen.contains(&"first-inside".to_owned()) && seen.contains(&"close".to_owned()));
}
