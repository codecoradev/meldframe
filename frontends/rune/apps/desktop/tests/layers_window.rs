//! The Layers panel of the editor root draws the rows in view (E8.3.3): the tree of the window does not grow with the file, and the list
//! follows a selection that is made somewhere else, through the shell's own `poll`. Headless on Linux, through the real app layer.

use meldframe_app::{Action, CameraOp, Panel};
use meldframe_desktop::State;
use meldframe_desktop::editor::{EDITOR_WINDOW_SIZE, Root};
use meldframe_desktop::headless;
use meldframe_protocol::Node;
use rune::{ElementInfo, Runtime};
use std::fmt::Write;

type Rt = Runtime<State>;

/// A grid of `n` squares on the page, 70 to a line and 10 points apart, so all of them show at the home camera of a window of this
/// size and a click on one lands on it and on no other.
fn grid(n: usize) -> Vec<Node> {
    let mut json = String::from("[");
    for i in 0..n {
        if i > 0 {
            json.push(',');
        }
        let (x, y) = ((i % 70) * 10, (i / 70) * 10);
        write!(
            json,
            r##"{{"id":"n{i}","type":"rect","name":"Node {i}","x":{x},"y":{y},"w":8,"h":8,"fill":"#3366cc"}}"##
        )
        .unwrap();
    }
    json.push(']');
    serde_json::from_str(&json).expect("the grid parses")
}

fn window(n: usize, layers_open: bool) -> Rt {
    let mut rt = headless::runtime_of(Root::Editor, EDITOR_WINDOW_SIZE, move || {
        let mut s = State::with_nodes(grid(n), true);
        s.act(Action::SetPanel {
            panel: Panel::Layers,
            open: layers_open,
        });
        s
    });
    settle(&mut rt);
    rt
}

fn settle(rt: &mut Rt) {
    for _ in 0..4 {
        rt.frame(0.0);
    }
    rt.settle_all();
    rt.frame(0.0);
}

fn element(rt: &Rt, key: &str) -> Option<ElementInfo> {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
}

/// The ids of the rows drawn, top to bottom.
fn shown(rt: &Rt) -> Vec<String> {
    let mut rows: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| e.role == "listitem")
        .collect();
    rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    rows.into_iter()
        .filter_map(|e| e.key)
        .map(|k| k.strip_prefix("layer-").expect("a row").to_owned())
        .collect()
}

#[test]
fn the_tree_of_the_editor_does_not_grow_with_the_file_and_the_open_panel_costs_a_window() {
    let (small, five, twenty) = (
        window(100, true).elements().len(),
        window(5_000, true).elements().len(),
        window(20_000, true).elements().len(),
    );
    assert_eq!(five, twenty, "four times the nodes, the same tree");
    assert!(small <= five);
    // 25,084 elements with the panel open at 5,000 nodes before the list drew only the rows in view, and 78 with it closed.
    let closed = window(5_000, false).elements().len();
    assert!(closed < 120, "{closed} elements with the panel closed");
    assert!(five < 320, "{five} elements with the panel open");
}

#[test]
fn a_selection_made_on_the_canvas_far_down_the_list_scrolls_the_list_to_its_row() {
    let mut rt = window(5_000, true);
    // The point of the node n3000 in the window, as the selection box the canvas draws for it says.
    rt.update(|s, _| {
        s.act(Action::Select {
            ids: vec!["n3000".into()],
        })
    });
    settle(&mut rt);
    let at = element(&rt, "selection").expect("the selection box").rect;
    let (x, y) = (at[0] + at[2] / 2.0, at[1] + at[3] / 2.0);
    rt.update(|s, _| s.act(Action::ClearSelection {}));
    // Back to the top of the list, where the row of n3000 is not drawn.
    rt.wheel(130.0, 300.0, 1_000_000.0);
    settle(&mut rt);
    assert!(
        element(&rt, "layer-n3000").is_none(),
        "{:?}",
        shown(&rt).first()
    );
    assert_eq!(shown(&rt)[0], "n4999", "the list is at its top");

    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(rt.state.app().state().selection, ["n3000"]);
    let row = element(&rt, "pick-n3000").expect("the list scrolled to the row");
    let card = element(&rt, "layers-body").expect("the card body").rect;
    assert!(
        row.rect[1] >= card[1] && row.rect[1] + row.rect[3] <= card[1] + card[3] + 0.01,
        "the row {:?} is inside the body {card:?}",
        row.rect
    );
    assert!(row.item_selected);
}

#[test]
fn a_selection_made_by_a_press_on_a_row_does_not_move_the_list() {
    let mut rt = window(5_000, true);
    rt.wheel(130.0, 300.0, -3_000.0);
    settle(&mut rt);
    // A row in the middle of what the card shows (the window also holds rows above and below it that nobody sees).
    let card = element(&rt, "layers-body").expect("the card body").rect;
    let middle = card[1] + card[3] / 2.0;
    let id = shown(&rt)
        .into_iter()
        .find(|id| {
            let r = element(&rt, &format!("layer-{id}")).unwrap().rect;
            r[1] <= middle && middle <= r[1] + r[3]
        })
        .expect("a row at the middle of the card");
    let before = element(&rt, &format!("pick-{id}")).unwrap().rect;
    let (x, y) = rt.find(&format!("pick-{id}")).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(rt.state.app().state().selection, std::slice::from_ref(&id));
    assert_eq!(
        element(&rt, &format!("pick-{id}")).unwrap().rect,
        before,
        "a row that is in view stays where it is"
    );
}

/// The idle frames: ten seconds at 60 Hz.
const IDLE_FRAMES: usize = 600;

#[test]
fn the_editor_with_the_list_open_commits_nothing_while_idle() {
    // The frame budget's idle run (C6) opens the bar. Here the list is open, polled every frame, and holds a window of rows: at rest,
    // with a followed selection and with a scrolled list, no input means no view committed.
    for (name, select, scrolled) in [
        ("at rest", false, false),
        ("a followed selection", true, false),
        ("a scrolled list", true, true),
    ] {
        let mut rt = window(5_000, true);
        if select {
            rt.update(|s, _| {
                s.act(Action::Select {
                    ids: vec!["n3000".into(), "n3001".into()],
                })
            });
            settle(&mut rt);
        }
        if scrolled {
            rt.wheel(130.0, 300.0, -4_000.0);
            settle(&mut rt);
        }
        let commits = rune::commit_generation();
        assert_eq!(
            rt.wake_deadline(),
            None,
            "{name}: something is to wake the window"
        );
        for k in 0..IDLE_FRAMES {
            assert!(
                !rt.frame(1.0 / 60.0),
                "{name}: idle frame {k} drew something"
            );
        }
        assert_eq!(
            rt.wake_deadline(),
            None,
            "{name}: something woke the window"
        );
        assert_eq!(
            rune::commit_generation(),
            commits,
            "{name}: a view was committed in {IDLE_FRAMES} idle frames"
        );
        // The control: one input commits a view (a pan does, as in the frame budget), or the zero above says nothing.
        rt.update(|s, _| {
            s.act(Action::Camera {
                op: CameraOp::Pan { dx: 5.0, dy: 0.0 },
            })
        });
        rt.frame(1.0 / 60.0);
        assert!(
            rune::commit_generation() > commits,
            "{name}: a pan did not commit a view"
        );
    }
}

#[test]
fn a_wheel_after_the_selection_was_followed_is_not_fought() {
    // The shell asks the list to show a row once for each change of the selection, from `poll`, which runs every frame: a person who
    // then scrolls the list away from the selected row is left where the wheel put them.
    let mut rt = window(5_000, true);
    rt.update(|s, _| {
        s.act(Action::Select {
            ids: vec!["n3000".into()],
        })
    });
    settle(&mut rt);
    assert!(element(&rt, "pick-n3000").is_some(), "followed");
    rt.wheel(130.0, 300.0, 1_000_000.0);
    settle(&mut rt);
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(shown(&rt)[0], "n4999", "the list stayed at the top");
    assert!(element(&rt, "pick-n3000").is_none());
}
