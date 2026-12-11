//! A window with nothing in it but the canvas: the app layer on a file, the held shape, and the way to draw it headless, as
//! element rectangles (the runtime, no GPU) or as pixels (Rune's own headless render on a software adapter).

use canvas_ui_rune::{Assets, SceneShape};
use meldframe_app::{Action, App};
use meldframe_protocol::Node;
use rune::{AppSpec, Cx, El, Env, Runtime, col};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

/// The size of the window and so of the canvas, in points.
pub const SIZE: (f32, f32) = (400.0, 300.0);

/// The state of the window: what the shell holds, less everything but the canvas.
pub struct Mini {
    pub app: App,
    pub shape: SceneShape,
}

type Make = Rc<dyn Fn() -> Mini>;

thread_local! {
    static MAKE: RefCell<Option<Make>> = const { RefCell::new(None) };
}

fn init() -> Mini {
    MAKE.with(|m| m.borrow().clone())
        .expect("a state maker was set")()
}

fn view(state: &Mini, _: &mut Cx<Mini>) -> El {
    col().w_full().h_full().child(canvas_ui_rune::view(
        &state.app,
        &state.shape,
        |s: &mut Mini, actions| {
            for a in actions {
                s.app.dispatch(a);
            }
        },
    ))
}

/// The nodes of a JSON file as the app layer loads them.
pub fn app_of(nodes: &str) -> App {
    let nodes: Vec<Node> = serde_json::from_str(nodes).expect("nodes parse");
    App::new("user:test", "test", 1, nodes, 0).expect("loads")
}

/// A state on `nodes` that reads its images from `assets`.
pub fn mini(nodes: &str, assets: Rc<dyn Assets>) -> impl Fn() -> Mini + 'static {
    let nodes = nodes.to_owned();
    move || Mini {
        app: app_of(&nodes),
        shape: SceneShape::with_assets(assets.clone()),
    }
}

/// The window in a headless runtime at scale 1 with its first frames run.
pub fn runtime(make: impl Fn() -> Mini + 'static) -> Runtime<Mini> {
    rune::text::set_system_fonts(false);
    MAKE.with(|m| *m.borrow_mut() = Some(Rc::new(make)));
    let mut rt = rune::App::new(AppSpec::new("canvas", SIZE, init, view))
        .headless_runtime(SIZE, Env::new(true, 1.0));
    for _ in 0..8 {
        if !rt.frame(0.0) && !rt.has_pending_input() {
            break;
        }
    }
    rt
}

/// Send actions, then draw.
pub fn act(rt: &mut Runtime<Mini>, actions: Vec<Action>) {
    rt.update(|s, _| actions.into_iter().for_each(|a| drop(s.app.dispatch(a))));
    rt.frame(0.0);
}

/// Whether the pixel tests may run: only on SwiftShader's Vulkan, which `VK_ICD_FILENAMES` names. Elsewhere they print SKIPPED,
/// and `MELDFRAME_REQUIRE_GPU=1` makes that a failure.
pub fn software_adapter() -> bool {
    let software = std::env::var("VK_ICD_FILENAMES").is_ok_and(|v| v.contains("swiftshader"));
    if !software {
        assert!(
            std::env::var_os("MELDFRAME_REQUIRE_GPU").is_none(),
            "MELDFRAME_REQUIRE_GPU is set and VK_ICD_FILENAMES names no SwiftShader ICD"
        );
        eprintln!(
            "SKIPPED: VK_ICD_FILENAMES does not name SwiftShader's Vulkan; pixels are that adapter's"
        );
    }
    software
}

/// The pixels of the window drawn headless to a PNG at scale 1, as `[r, g, b, a]` read by `Pixels::at`.
pub fn render(make: impl Fn() -> Mini + 'static, name: &str) -> Pixels {
    rune::text::set_system_fonts(false);
    MAKE.with(|m| *m.borrow_mut() = Some(Rc::new(make)));
    let out =
        std::env::temp_dir().join(format!("canvas-ui-rune-{}-{name}.png", std::process::id()));
    let argv = [
        "--snap".to_owned(),
        out.display().to_string(),
        "--size".to_owned(),
        format!("{}x{}", SIZE.0 as u32, SIZE.1 as u32),
        "--scale".to_owned(),
        "1".to_owned(),
    ];
    rune::App::new(AppSpec::new("canvas", SIZE, init, view))
        .args(argv)
        .try_run()
        .expect("the headless render runs");
    let pixels = Pixels::read(&out);
    // `MELDFRAME_KEEP_PNG=<dir>` keeps the render, to look at it.
    if let Some(dir) = std::env::var_os("MELDFRAME_KEEP_PNG") {
        std::fs::copy(&out, std::path::Path::new(&dir).join(format!("{name}.png"))).ok();
    }
    std::fs::remove_file(&out).ok();
    pixels
}

/// A decoded render.
pub struct Pixels {
    width: u32,
    channels: usize,
    data: Vec<u8>,
}

impl Pixels {
    fn read(path: &Path) -> Pixels {
        let file = std::fs::File::open(path).expect("the render wrote a PNG");
        let mut reader = png::Decoder::new(std::io::BufReader::new(file))
            .read_info()
            .expect("a PNG");
        let mut data = vec![0; reader.output_buffer_size().expect("a size")];
        let info = reader.next_frame(&mut data).expect("a frame");
        let channels = info.color_type.samples();
        assert!(channels >= 3, "an RGB or RGBA render");
        Pixels {
            width: info.width,
            channels,
            data,
        }
    }

    /// The colour at a pixel of the window, `[r, g, b]`.
    pub fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let i = (y as usize * self.width as usize + x as usize) * self.channels;
        [self.data[i], self.data[i + 1], self.data[i + 2]]
    }
}

/// Whether two colours are within `tolerance` on every channel.
pub fn near(a: [u8; 3], b: [u8; 3], tolerance: u8) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= tolerance)
}

/// The `fill` the scene file (a JSON array of nodes) gives the node `id`, as the file writes it.
pub fn fill_of(scene: &str, id: &str) -> String {
    let nodes: serde_json::Value = serde_json::from_str(scene).expect("a scene file");
    nodes
        .as_array()
        .and_then(|all| all.iter().find(|n| n["id"] == id))
        .and_then(|n| n["fill"].as_str())
        .expect("a node with a fill")
        .to_lowercase()
}
