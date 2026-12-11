//! The frame budget (C4) and the idle frames (C6) of the canvas with the real app layer at 5,000 nodes, on the real shell in Rune's
//! headless runtime: the view, the layout of the elements and the instances, and nothing presented. That is the CPU part of a
//! frame. It is no part of the criteria as written (`docs/spikes/rune-desktop-spike.md`, sections 7 and 9: a real GPU path, a window,
//! 300 ticks with the frame interval measured between presented frames), so what these tests say is narrower and says it
//! exactly:
//!
//! - what must hold in any build, and is asserted: a pan and a zoom work out no scene and build no shape or element (the epoch,
//!   the resolves and the builds do not move), and a window with no input commits no view in the frames of 60 s at 60 Hz (3,600 of
//!   them in a release build, 120 in a debug one) after the first paint, runs no motion in any of those frames (`Runtime::frame`
//!   answers false: a loop the renderer owns, which draws every tick, commits no view and arms no wake, answers true), with a
//!   control that one input does commit a view;
//! - what is asserted only when `MELDFRAME_ENFORCE_FRAME_BUDGET` is `1` (and meant for a release build on a machine with nothing
//!   else running, since the time of a tick is the machine's): the CPU time of a pan and of a zoom tick is within the budget of
//!   one frame, p95 at most 18 ms and none over 20 ms, which is a necessary condition for C4 (the GPU part is not measured, and
//!   a tick that costs more than 20 ms on the CPU cannot be a frame under 20 ms) and not a sufficient one;
//! - what is printed and not judged: the p50, p95, p99 and maximum of the tick of a pan, a zoom and a pointer move (a view that
//!   runs with no camera change, so what the camera adds can be read off) in both builds (`--nocapture`).
//!
//! The file is generated here (a page, 50 frames and 4,949 rectangles: 5,000 nodes, all visible at fit), not the one of
//! `tools/hit-perf.mjs` that `meldframe-measure c4` reads, so the numbers are of another file of the same size. It comes in three
//! kinds: square rectangles, rectangles with a corner radius of 2 (every corner is four cubics of the shape, and the tick of the
//! window costs several times as much for them: see the numbers of the status note of E8.3.2), and the rounded ones with a gradient
//! on every seventh, a blurred shadow on every eleventh and a clipping frame that cuts in every tenth frame, which are the boxes
//! that are elements of their own (`canvas-ui-rune`, `tree`).
//!
//! Run in release for the numbers that count: `cargo test --release --locked -p meldframe-desktop --test frame_budget -- --nocapture
//! --test-threads=1`, and with `MELDFRAME_ENFORCE_FRAME_BUDGET=1` to make the bound a failure.

use meldframe_app::{Action, CameraOp, Point};
use meldframe_desktop::{State, headless};
use meldframe_protocol::Node;
use rune::Mods;
use serde_json::json;
use std::time::Instant;

/// No frame over this long [E, section 7 of the spike note].
const FRAME_LIMIT_MS: f64 = 20.0;
/// p95 of the frame at most this long [E, the same].
const P95_LIMIT_MS: f64 = 18.0;
/// The ticks of each gesture [E: at least 300] and the frames of the idle run (60 s at 60 Hz). A debug build runs a tick in about
/// 250 ms at this size, so its run is a few percent of that: it checks that nothing is rebuilt and nothing is committed, not the budget.
const TICKS: usize = if cfg!(debug_assertions) { 12 } else { 300 };
const IDLE_FRAMES: usize = if cfg!(debug_assertions) { 120 } else { 3_600 };

/// The kinds of file.
#[derive(Clone, Copy)]
enum Kind {
    /// Rectangles with square corners.
    Square,
    /// Rectangles with a corner radius of 2.
    Rounded,
    /// The rounded ones, and the boxes that need an element of their own.
    Rich,
    /// The rounded ones with every third leaf a short text (1,650 texts), each an element of its own that Rune lays out and shapes.
    Text,
}

/// A page, 50 frames and 4,949 rectangles in them.
fn file(kind: Kind) -> Vec<Node> {
    let rich = matches!(kind, Kind::Rich);
    let radius = if matches!(kind, Kind::Square) { 0 } else { 2 };
    let mut nodes = vec![
        json!({"id": "page", "type": "frame", "x": 0, "y": 0, "w": 1000, "h": 1000, "fill": "#f4f4f5"}),
    ];
    for f in 0..50 {
        let (x, y) = ((f % 10) * 98 + 10, (f / 10) * 190 + 10);
        nodes.push(json!({"id": format!("f{f}"), "type": "frame", "parentId": "page", "x": x, "y": y, "w": 90, "h": 180, "fill": "#ffffff"}));
    }
    for i in 0..4949 {
        let (f, k) = (i % 50, i / 50);
        let mut n = json!({
            "id": format!("r{i}"), "type": "rect", "parentId": format!("f{f}"),
            "x": (k % 9) * 10, "y": (k / 9) * 10, "w": 8, "h": 8, "fill": "#336699", "radius": radius,
        });
        if rich {
            if i % 7 == 0 {
                n["gradient"] = json!({"kind": "linear", "angle": 45, "stops": [{"pos": 0, "color": "#ff0000"}, {"pos": 1, "color": "#0000ff"}]});
            }
            if i % 11 == 0 {
                n["shadows"] =
                    json!([{"x": 0, "y": 2, "blur": 8, "spread": 0, "color": "#00000040"}]);
            }
            // The first rectangle of each tenth frame sticks out of it, so the frame's clip cuts.
            if f % 10 == 0 && k == 0 {
                n["x"] = json!(80);
            }
        }
        if matches!(kind, Kind::Text) && i % 3 == 0 {
            n = json!({
                "id": format!("r{i}"), "type": "text", "parentId": format!("f{f}"),
                "x": (k % 9) * 10, "y": (k / 9) * 10, "w": 40, "h": 10, "fill": "#336699",
                "text": format!("Item {i} of the list"), "fontSize": 8,
            });
        }
        nodes.push(n);
    }
    serde_json::from_value(json!(nodes)).expect("the file parses")
}

fn runtime(nodes: Vec<Node>) -> rune::Runtime<State> {
    headless::runtime(move || State::with_nodes(nodes.clone(), true))
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

/// What a gesture did to the camera over its ticks: the farthest the origin got from where it began (in screen pixels) and the
/// largest zoom factor either way (1.0 for none). The camera of the last tick says little: the gestures go forth and back, so
/// it ends where it began, up to rounding.
#[derive(Debug, Clone, Copy, Default)]
struct Travel {
    far: f64,
    zoomed: f64,
}

/// The CPU time of `TICKS` ticks of a gesture, in ms, sorted, and how far the camera went: each tick sends one action and runs
/// one frame.
fn ticks(rt: &mut rune::Runtime<State>, gesture: impl Fn(usize) -> Action) -> (Vec<f64>, Travel) {
    let start = rt.state.app().state().camera;
    let mut travel = Travel {
        far: 0.0,
        zoomed: 1.0,
    };
    let mut cpu: Vec<f64> = (0..TICKS)
        .map(|k| {
            let t = Instant::now();
            rt.update(|s, _| s.act(gesture(k)));
            rt.frame(1.0 / 60.0);
            let ms = t.elapsed().as_secs_f64() * 1e3;
            let now = rt.state.app().state().camera;
            travel.far = travel.far.max((now.x - start.x).hypot(now.y - start.y));
            let ratio = now.zoom / start.zoom;
            travel.zoomed = travel.zoomed.max(ratio).max(1.0 / ratio);
            ms
        })
        .collect();
    cpu.sort_by(f64::total_cmp);
    (cpu, travel)
}

fn pan(k: usize) -> Action {
    // Back and forth by a quarter of the window width over 60 ticks, as a drag at 60 Hz would move it.
    let dx = if (k / 30).is_multiple_of(2) {
        7.5
    } else {
        -7.5
    };
    Action::Camera {
        op: CameraOp::Pan { dx, dy: 0.0 },
    }
}

fn zoom(k: usize) -> Action {
    let factor = if (k / 30).is_multiple_of(2) {
        1.03
    } else {
        1.0 / 1.03
    };
    Action::Camera {
        op: CameraOp::ZoomAt {
            factor,
            at: Point { x: 450.0, y: 300.0 },
        },
    }
}

/// The pointer moving across the canvas with no button down: the view runs, the camera does not move.
fn hover(k: usize) -> Action {
    canvas_ui_rune::hover(
        10.0 + (k % 800) as f32,
        10.0 + (k % 500) as f32,
        Mods::default(),
        &canvas_ui_rune::Space::default(),
    )
}

fn judge(name: &str, cpu: &[f64], enforce: bool) {
    let (p50, p95, p99, max) = (
        percentile(cpu, 0.5),
        percentile(cpu, 0.95),
        percentile(cpu, 0.99),
        cpu[cpu.len() - 1],
    );
    eprintln!(
        "{name}: {} ticks, tick CPU p50 {p50:.3} p95 {p95:.3} p99 {p99:.3} max {max:.3} ms ({} build, CPU only, no GPU)",
        cpu.len(),
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
    );
    if enforce {
        assert!(
            p95 <= P95_LIMIT_MS,
            "{name}: p95 {p95:.3} ms is over {P95_LIMIT_MS} ms"
        );
        assert!(
            max <= FRAME_LIMIT_MS,
            "{name}: a tick took {max:.3} ms, over {FRAME_LIMIT_MS} ms"
        );
    }
}

fn camera_moves_cost_no_work(name: &str, nodes: Vec<Node>) {
    camera_moves_cost_no_work_at(name, nodes, 1.0);
}

/// [`camera_moves_cost_no_work`] with the camera first zoomed to `start`, which a file of small texts is seen at from far away
/// (their level of detail, `canvas-ui-rune`'s `lod`, leaves them out): the gestures that follow must cross no font size, so the zoom
/// is chosen with room for the largest zoom of a gesture (a pan and a zoom gesture of 30 ticks go to a factor of 1.03^30, about 2.4, either way).
fn camera_moves_cost_no_work_at(name: &str, nodes: Vec<Node>, start: f64) {
    let total = nodes.len();
    assert_eq!(total, 5_000, "the file has the size the criterion names");
    let mut rt = runtime(nodes);
    if start != 1.0 {
        rt.update(|s, _| {
            s.act(Action::Camera {
                op: CameraOp::ZoomAt {
                    factor: start,
                    at: Point { x: 450.0, y: 300.0 },
                },
            })
        });
        rt.frame(1.0 / 60.0);
    }
    let (builds, epoch, resolves) = (
        rt.state.shape().builds(),
        rt.state.app().scene_epoch(),
        rt.state.app().scene_resolves(),
    );
    // Once for the first frame, and once more when the zoom took the texts out (a file with no text is built once).
    assert!(
        builds == 1 || (start != 1.0 && builds == 2),
        "the first frame built the shape once: {builds}"
    );
    let enforce = std::env::var_os("MELDFRAME_ENFORCE_FRAME_BUDGET").is_some_and(|v| v == "1");
    // Half of the first leg of a gesture is the least it moves: the legs are 30 ticks long (fewer in a debug build).
    let leg = TICKS.min(30) as f64 / 2.0;
    for (gesture, f, judged) in [
        ("pan", pan as fn(usize) -> Action, enforce),
        ("zoom", zoom, enforce),
        ("pointer move", hover, false),
    ] {
        let (cpu, travel) = ticks(&mut rt, f);
        judge(&format!("{name}, {gesture}"), &cpu, judged);
        match gesture {
            "pan" => assert!(
                travel.far >= leg * 7.5 && travel.zoomed < 1.0 + 1e-9,
                "{name}: the pan moved the origin by {:.3} px at most (and zoomed {:.6})",
                travel.far,
                travel.zoomed
            ),
            "zoom" => assert!(
                travel.zoomed >= 1.03_f64.powf(leg),
                "{name}: the zoom changed the scale by a factor of {:.6} at most",
                travel.zoomed
            ),
            _ => assert!(
                travel.far < 1e-9 && travel.zoomed < 1.0 + 1e-9,
                "{name}: a pointer move moved the camera: {travel:?}"
            ),
        }
    }
    assert_eq!(
        rt.state.shape().builds(),
        builds,
        "{name}: a camera tick built the scene again"
    );
    assert_eq!(rt.state.app().scene_epoch(), epoch);
    assert_eq!(
        rt.state.app().scene_resolves(),
        resolves,
        "{name}: a camera tick worked the scene out again"
    );
}

#[test]
fn a_pan_and_a_zoom_at_5000_square_nodes_work_nothing_out_and_the_tick_is_measured() {
    camera_moves_cost_no_work("square", file(Kind::Square));
}

#[test]
fn the_same_with_rounded_corners() {
    camera_moves_cost_no_work("rounded", file(Kind::Rounded));
}

#[test]
fn the_same_with_boxes_that_are_elements_of_their_own() {
    camera_moves_cost_no_work("rich", file(Kind::Rich));
}

#[test]
fn the_same_with_1650_texts() {
    camera_moves_cost_no_work("text", file(Kind::Text));
}

/// The same file seen from far away, where its texts (size 8, 0.8 pixels high at this zoom) are under the level of detail and are not
/// drawn: the cost of the texts that nobody can read.
#[test]
fn the_same_with_1650_texts_seen_from_far_away() {
    camera_moves_cost_no_work_at("text, far", file(Kind::Text), 0.1);
}

#[test]
fn a_window_with_no_input_commits_no_view_in_sixty_seconds_at_60_hz() {
    for (name, nodes) in [
        ("square", file(Kind::Square)),
        ("rounded", file(Kind::Rounded)),
        ("rich", file(Kind::Rich)),
        ("text", file(Kind::Text)),
    ] {
        let mut rt = runtime(nodes);
        let (commits, builds) = (rune::commit_generation(), rt.state.shape().builds());
        // Nothing asks the host to wake up: no animation, loop or timer is running (`Runtime::wake_deadline` is what a window
        // reads to know when to draw next without an input).
        assert_eq!(
            rt.wake_deadline(),
            None,
            "{name}: something is to wake the window at rest"
        );
        // `Runtime::frame` answers whether motion is still running (the runtime's `animating`). A renderer-owned loop (`LoopSpec`)
        // draws every tick, commits no view and arms no wake, so neither the commit count nor `wake_deadline` below can see it:
        // this answer does.
        for k in 0..IDLE_FRAMES {
            assert!(
                !rt.frame(1.0 / 60.0),
                "{name}: idle frame {k} drew something with no input"
            );
        }
        assert_eq!(
            rt.wake_deadline(),
            None,
            "{name}: something woke the window at rest"
        );
        assert_eq!(
            rune::commit_generation(),
            commits,
            "{name}: a view was committed in {IDLE_FRAMES} frames with no input"
        );
        assert_eq!(
            rt.state.shape().builds(),
            builds,
            "{name}: the scene was built while idle"
        );
        // The control: one input must commit a view, or the zero above says nothing.
        rt.update(|s, _| {
            s.act(Action::Camera {
                op: CameraOp::Pan { dx: 5.0, dy: 0.0 },
            })
        });
        rt.frame(1.0 / 60.0);
        assert!(
            rune::commit_generation() > commits,
            "{name}: an input did not commit a view, so the idle count means nothing"
        );
    }
}
