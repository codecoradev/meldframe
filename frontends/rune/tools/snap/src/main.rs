//! The agent-checkable UI harness of the Rune desktop (E8.3.11). It does for the native client what the browser scripts under
//! `packages/*/scripts/` do for the web client: it opens a named state in the desktop window with no display, replays scripted
//! input, and writes what an agent asserts on, the element tree and the state of the app layer as JSON, and a PNG.
//!
//! ```text
//! meldframe-snap <state> [--script FILE] [--dump FILE|-] [--png FILE] [--scenes DIR]
//! meldframe-snap --list [--scenes DIR]
//! meldframe-snap --kit <control>:<state>:<theme> [--dump FILE|-] [--png FILE]
//! ```
//!
//! Run it from `frontends/rune/` with `cargo run --locked -p meldframe-snap -- selected --dump out.json`. With neither `--dump` nor
//! `--png` the dump goes to standard output. Exit codes: 0 done; 1 the PNG could not be rendered (the dump was written first);
//! 2 a state, a script or an argument that is not right (the message says which).
//!
//! `--kit` renders one control of the Rune UI kit (E8.3.1) in one state and theme on a page of its own, such as
//! `button-primary:hover:dark`, `field-error:focus:light` or `switch:selected:dark`, with the same two outputs: the dump is the one
//! the goldens of `meldframe-ui-rune` hold (`meldframe-kit/1`: the elements with their fill, border and ink, and the
//! accessibility tree), the PNG is Rune's headless render of the page. A state a control has no meaning for is refused (exit 2) with
//! the ones it has.
//!
//! # A state
//!
//! A state is the file `<name>.json` of the scenes directory (`tools/snap/scenes`, or `--scenes`): `{"nodes": [...], "steps":
//! [...], "root": "bar", "window": [900, 640]}`, the nodes as the protocol reads them and the rest optional. The window opens on
//! those nodes as a connected file; the steps run, then `--script`'s steps (a JSON list in a file), then the dump is taken.
//! `root` is the root view: `"bar"` (the default of a state file: the bar of Move and Undo over the canvas, which the canvas tests and
//! the measurements draw) or `"editor"` (the editor layout of E8.3.3: the cards, the tool bar and the status over the canvas). `window` is the
//! size in points the window opens at; the editor states are at 1440 by 900 and 1280 by 800.
//!
//! # A script
//!
//! A JSON list of steps, each an object with one key. After each step the window draws a frame.
//!
//! | step | meaning |
//! | --- | --- |
//! | `{"click": [x, y]}` | press and release the pointer at a point of the window, in points |
//! | `{"click_canvas": [x, y]}` | the same at a point of the canvas (points from the top left corner of the element keyed `canvas-host`: world units at the home camera) |
//! | `{"down_canvas": [x, y]}`, `{"move_canvas": [x, y]}`, `{"up_canvas": [x, y]}` | the primary button down, the pointer moving (a drag after a down, a hover otherwise) and the button up, at points of the canvas: a gesture can be left in progress for the dump |
//! | `{"press": "move"}` | click the element with this key: `move`, `undo` on the bar root; on the editor root `tool-select`, `tool-frame`, `tool-rectangle`, `tool-ellipse`, `tool-text`, `undo`, `redo`, `layers-toggle`, `right-toggle` (the `key` fields of the dump) |
//! | `{"key": "ArrowRight"}` | `Action::Key` for that key with the focus on the page; `{"key": {...}}` takes a whole `KeyInput` |
//! | `{"action": {...}}` | any `Action` of the app layer as its JSON reads, such as `{"type": "select", "ids": ["r1"]}` |
//!
//! A click, a drag and a hover are the window's own input: Rune sends them to the canvas, which sends `Action::Pointer`, and the
//! pointer machine of the app layer decides what they come to. A step that cannot run (a key that no element has) ends the run with exit code 2.
//!
//! # The dump
//!
//! One JSON object, keys in sorted order and numbers rounded to hundredths, so two runs of the same state give the same bytes:
//!
//! - `format`: `"meldframe-snap/1"`; `state`: the name; `steps`: how many steps ran; `window`: `[width, height]` in points.
//! - `app`: `selection` (ids, in order), `tool`, `panels` (`layers`, `properties`, `variables`, `collapsed`), `rightTab`, `camera` (`x`, `y`, `zoom`), `viewport` (the size the canvas reported), `pointer` (the
//!   `hover`, the `cursor` and the `gesture` in progress, as the app layer's JSON), `connection` (the app layer's JSON: `{"type": "live"}`, `"connecting"`, `"reconnecting"`, ...), `history` (`canUndo`, `canRedo`,
//!   `undoSteps`), `pending` (ops waiting for the server's confirmation), `outbox` (effects the app asked of a transport that
//!   this window does not have), and `nodes` (`id`, `type`, `parentId`, `x`, `y`, `w`, `h` of every node, in the app's order).
//! - `elements`: the window's elements in tree order, each with `path`, `key` (the name an element is found by, or null), `role`,
//!   `label` (its accessible name), `text` (the text it shows), `rect` (`[x, y, width, height]` in points of the window), `fill`
//!   (`#rrggbbaa`), `radius`, `opacity` (own, not multiplied down), `scale` (the zoom it is drawn at: the canvas element's is the camera's), `focusable` and
//!   `parent` (an index into `elements`, null for the first). The scene is one element (key `canvas`, its `rect` is where the camera
//!   draws it): what it paints is the PNG's, and the boxes it paints are `app.nodes`. The overlay over it is a few small
//!   elements under `overlay`, each with its own rectangle: `selection`, `handle-<nw|n|ne|e|se|s|sw|w>`, `hover`, `marquee`,
//!   `follow-<id>`, `insertion`, `resize` and `draw`.
//!
//! ```json
//! {"format": "meldframe-snap/1", "state": "selected", "steps": 1, "window": [900.0, 640.0],
//!  "app": {"selection": ["r1"], "connection": {"type": "live"}, "history": {"canUndo": false, "canRedo": false, "undoSteps": 0}, "...": "..."},
//!  "elements": [{"path": "#0/bar/move", "key": "move", "role": "button", "label": "Move", "text": null,
//!                "rect": [12.0, 6.0, 72.0, 28.0], "opacity": 1.0, "parent": 1, "...": "..."}]}
//! ```
//!
//! The PNG is rendered by Rune's headless renderer on the adapter wgpu finds, so its pixels are that adapter's: on Linux with no
//! GPU name SwiftShader's Vulkan (`VK_ICD_FILENAMES=<path>/vk_swiftshader_icd.json`). A PNG from a software adapter is a picture
//! to look at, not a golden to compare with another machine's. Not verified: no macOS window or Metal render was made.

mod dump;
mod scene;
mod script;

use meldframe_desktop::{State, headless};
use meldframe_ui_rune::gallery;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, Default)]
struct Args {
    state: Option<String>,
    scenes: Option<PathBuf>,
    script: Option<PathBuf>,
    dump: Option<String>,
    png: Option<PathBuf>,
    kit: Option<String>,
    list: bool,
}

fn parse(argv: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut args = Args::default();
    let mut argv = argv;
    while let Some(a) = argv.next() {
        let mut value = |flag: &str| argv.next().ok_or_else(|| format!("{flag} takes a value"));
        match a.as_str() {
            "--scenes" => args.scenes = Some(value("--scenes")?.into()),
            "--script" => args.script = Some(value("--script")?.into()),
            "--dump" => args.dump = Some(value("--dump")?),
            "--png" => args.png = Some(value("--png")?.into()),
            "--kit" => args.kit = Some(value("--kit")?),
            "--list" => args.list = true,
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
            name if args.state.is_none() => args.state = Some(name.to_owned()),
            _ => return Err("one state at a time".into()),
        }
    }
    Ok(args)
}

/// The window on the state's file with its own steps and then `extra` replayed.
fn replayed(scene: &scene::Scene, extra: &[script::Step]) -> Result<rune::Runtime<State>, String> {
    let nodes = scene.nodes.clone();
    let mut rt = headless::runtime_of(scene.root.into(), scene.size(), move || {
        State::with_nodes(nodes.clone(), true)
    });
    script::replay(&mut rt, &scene.steps)?;
    script::replay(&mut rt, extra)?;
    Ok(rt)
}

/// One control of the kit: the dump and, with `--png`, the render.
fn run_kit(id: &str, args: &Args) -> Result<ExitCode, String> {
    let page = gallery::parse(id)?;
    let text = dump::text(&gallery::dump(&gallery::runtime(gallery::parse(id)?)));
    match args.dump.as_deref() {
        Some("-") => print!("{text}"),
        Some(path) => std::fs::write(path, &text).map_err(|e| format!("{path}: {e}"))?,
        None if args.png.is_none() => print!("{text}"),
        None => {}
    }
    let Some(png) = &args.png else {
        return Ok(ExitCode::SUCCESS);
    };
    match gallery::snap(&page, png) {
        Ok(()) => Ok(ExitCode::SUCCESS),
        Err(e) => {
            eprintln!("the PNG was not rendered: {e}");
            Ok(ExitCode::from(1))
        }
    }
}

fn run(args: Args) -> Result<ExitCode, String> {
    if let Some(id) = &args.kit {
        if args.state.is_some() || args.script.is_some() {
            return Err("--kit takes no state and no script".into());
        }
        return run_kit(id, &args);
    }
    let dir = args
        .scenes
        .clone()
        .unwrap_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/scenes").into());
    if args.list {
        println!("{}", scene::names(&dir).join("\n"));
        return Ok(ExitCode::SUCCESS);
    }
    let name = args
        .state
        .as_deref()
        .ok_or("a state name is needed (--list names them)")?;
    let scene = scene::load(&dir, name)?;
    let extra = match &args.script {
        Some(path) => script::parse(
            &std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?,
        )?,
        None => Vec::new(),
    };
    let rt = replayed(&scene, &extra)?;
    let text = dump::text(&dump::dump(
        name,
        scene.steps.len() + extra.len(),
        scene.size(),
        &rt,
    ));
    match args.dump.as_deref() {
        Some("-") => print!("{text}"),
        Some(path) => std::fs::write(path, &text).map_err(|e| format!("{path}: {e}"))?,
        None if args.png.is_none() => print!("{text}"),
        None => {}
    }
    let Some(png) = &args.png else {
        return Ok(ExitCode::SUCCESS);
    };
    // The picture is of the same state: the window that renders it is made on the state the replay ended in.
    drop(rt);
    let (root, window) = (scene.root.into(), scene.size());
    let made = move || {
        let mut rt = replayed(&scene, &extra).expect("the steps ran once already");
        std::mem::replace(&mut rt.state, State::offline())
    };
    match headless::snap_of(root, window, made, png) {
        Ok(()) => Ok(ExitCode::SUCCESS),
        Err(e) => {
            eprintln!("the PNG was not rendered: {e}");
            Ok(ExitCode::from(1))
        }
    }
}

fn main() -> ExitCode {
    match parse(std::env::args().skip(1)).and_then(run) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("meldframe-snap: {message}");
            ExitCode::from(2)
        }
    }
}
