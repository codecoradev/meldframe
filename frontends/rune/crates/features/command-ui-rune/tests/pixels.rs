//! What the tree dump of the sheet and the palette cannot say, read in the pixels of Rune's headless render (E8.3.10): the sheet's
//! card is `surface-raised` and a key chip is `field`; the palette's card is `surface-raised` over a scrim, its highlighted row is
//! `control`, a row that cannot run is drawn dimmer than one that can; all in both themes. The render needs a Vulkan adapter (SwiftShader's, `VK_ICD_FILENAMES`, as in
//! `meldframe-ui-rune`'s `tests/pixels.rs`); without one the test prints SKIPPED, and pull request CI has none. The pixels are that
//! adapter's, so a few are read with a tolerance and no PNG is kept.

use command_ui_rune::{Handlers, Palette, Sheet};
use meldframe_app::App;
use meldframe_app::keys::sheet::{SheetGroup, sheet};
use meldframe_ui_rune::bound::{self, Colour, Theme};
use meldframe_ui_rune::controls::mount;
use meldframe_ui_rune::gallery::snap_spec;
use rune::{AppSpec, Cx, El, Env, TextEdit, col};
use std::cell::Cell;

#[derive(Debug)]
struct Page {
    theme: Theme,
    groups: Vec<SheetGroup>,
}

thread_local! {
    static THEME: Cell<Option<Theme>> = const { Cell::new(None) };
}

fn init() -> Page {
    Page {
        theme: THEME.get().expect("a theme was set"),
        groups: sheet(false, true),
    }
}

fn view(p: &Page, cx: &mut Cx<Page>) -> El {
    let k = bound::shared_kit(p.theme);
    let mut layer = Vec::new();
    Sheet::new(&p.groups).build(&k, &mut layer, |_: &mut Page| {});
    mount(
        cx,
        &k,
        col().fill(bound::colour(p.theme, Colour::Canvas)),
        layer,
    )
}

const SIZE: (f32, f32) = (420.0, 640.0);

/// The window of the palette, wide enough for its card at full width.
const WIDE: (f32, f32) = (640.0, 640.0);

fn software() -> bool {
    let software = std::env::var("VK_ICD_FILENAMES").is_ok_and(|v| v.contains("swiftshader"));
    if !software {
        assert!(
            std::env::var_os("MELDFRAME_REQUIRE_GPU").is_none(),
            "MELDFRAME_REQUIRE_GPU is set and VK_ICD_FILENAMES names no SwiftShader ICD"
        );
        eprintln!(
            "SKIPPED: VK_ICD_FILENAMES does not name SwiftShader's Vulkan; the pixels are that adapter's"
        );
    }
    software
}

fn srgb8(theme: Theme, role: Colour) -> [f32; 3] {
    let hex = bound::colour(theme, role).hex();
    [1, 3, 5].map(|i| f32::from(u8::from_str_radix(&hex[i..i + 2], 16).expect("hex")))
}

fn near(got: [f32; 3], want: [f32; 3], what: &str) {
    assert!(
        got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 6.0),
        "{what}: {got:?} is not {want:?}"
    );
}

/// The element keyed `key` on a runtime of `spec`, after its first frames: its box.
fn rect<S: 'static>(spec: AppSpec<S>, size: (f32, f32), theme: Theme, key: &str) -> [f32; 4] {
    rune::text::set_system_fonts(false);
    let mut rt = rune::App::new(spec).headless_runtime(size, Env::new(theme == Theme::Dark, 1.0));
    for _ in 0..4 {
        rt.frame(0.0);
    }
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no {key}"))
        .rect
}

/// The render of `spec` as RGBA with its width, read back from the PNG the headless renderer writes.
struct Image {
    width: usize,
    rgba: Vec<u8>,
}

impl Image {
    fn render<S: 'static>(spec: AppSpec<S>, what: &str, theme: Theme) -> Image {
        let path = std::env::temp_dir().join(format!(
            "meldframe-{what}-{}-{}.png",
            std::process::id(),
            theme.name()
        ));
        snap_spec(spec, &path).expect("the render runs");
        let mut reader = png::Decoder::new(std::fs::File::open(&path).unwrap())
            .read_info()
            .unwrap();
        let mut rgba = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut rgba).unwrap();
        // `MELDFRAME_SNAP_DIR=<dir>` keeps the render to look at.
        if let Some(dir) = std::env::var_os("MELDFRAME_SNAP_DIR") {
            std::fs::copy(
                &path,
                std::path::Path::new(&dir).join(format!("{what}-{}.png", theme.name())),
            )
            .ok();
        }
        std::fs::remove_file(&path).ok();
        Image {
            width: info.width as usize,
            rgba,
        }
    }

    fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let i = (y as usize * self.width + x as usize) * 4;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]].map(f32::from)
    }

    /// The pixel of the box `r` that is farthest from `ground`: the ink of a text in it.
    fn ink(&self, r: [f32; 4], ground: [f32; 3]) -> [f32; 3] {
        let mut best = (0.0, ground);
        for y in r[1] as usize..(r[1] + r[3]) as usize {
            for x in r[0] as usize..(r[0] + r[2]) as usize {
                let p = self.at(x as f32, y as f32);
                let d: f32 = p.iter().zip(ground).map(|(a, b)| (a - b).abs()).sum();
                if d > best.0 {
                    best = (d, p);
                }
            }
        }
        best.1
    }
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum()
}

#[test]
fn the_card_is_surface_raised_and_a_key_chip_is_field_in_both_themes() {
    if !software() {
        return;
    }
    for theme in Theme::ALL {
        THEME.set(Some(theme));
        let img = Image::render(AppSpec::new("sheet", SIZE, init, view), "sheet", theme);
        let [x, y, _, h] = rect(
            AppSpec::new("sheet", SIZE, init, view),
            SIZE,
            theme,
            "sheet",
        );
        near(
            img.at(x + 3.0, y + h / 2.0),
            srgb8(theme, Colour::SurfaceRaised),
            &format!("the card {}", theme.name()),
        );
        // The first chip: Option key labels are written "V" for the Select tool; its fill is inside its hairline edge.
        let [cx, cy, cw, _] = rect(
            AppSpec::new("sheet", SIZE, init, view),
            SIZE,
            theme,
            "key-V",
        );
        near(
            img.at(cx + cw / 2.0, cy + 2.0),
            srgb8(theme, Colour::Field),
            &format!("a key chip {}", theme.name()),
        );
    }
}

/// The palette page: the canvas colour behind, the card open on the entries of an empty file with nothing typed.
struct Open {
    theme: Theme,
    app: App,
    query: TextEdit,
}

fn open_init() -> Open {
    Open {
        theme: THEME.get().expect("a theme was set"),
        app: App::new("user:test", "test", 1, Vec::new(), 0).expect("an empty file loads"),
        query: TextEdit::default(),
    }
}

fn open_view(p: &Open, cx: &mut Cx<Open>) -> El {
    let k = bound::shared_kit(p.theme);
    let mut layer = Vec::new();
    let shown = p.app.palette("", false);
    Palette::new(&shown, &p.query, None).build(
        &k,
        &mut layer,
        Handlers {
            edit: |p: &mut Open| &mut p.query,
            typed: |_| {},
            pick: |_, _| {},
            run: |_, _| {},
            close: |_| {},
        },
    );
    mount(
        cx,
        &k,
        col().fill(bound::colour(p.theme, Colour::Canvas)),
        layer,
    )
}

#[test]
fn the_palette_is_a_card_over_a_scrim_with_the_highlighted_row_filled_and_a_row_that_cannot_run_dimmer()
 {
    if !software() {
        return;
    }
    for theme in Theme::ALL {
        THEME.set(Some(theme));
        let spec = || AppSpec::new("palette", WIDE, open_init, open_view);
        let img = Image::render(spec(), "palette", theme);
        let name = theme.name();
        // The scrim is a wash over the canvas, and a corner shows the canvas under it: the canvas at what the wash lets through.
        let canvas = srgb8(theme, Colour::Canvas);
        let wash = bound::effect(theme, bound::Effect::Scrim);
        assert!(
            wash.a > 0.2 && wash.a < 0.8,
            "a wash that shows the canvas: {}",
            wash.a
        );
        let through = canvas.map(|c| c * (1.0 - wash.a));
        near(img.at(2.0, 2.0), through, &format!("the corner {name}"));
        let [x, y, w, h] = rect(spec(), WIDE, theme, "palette");
        let raised = srgb8(theme, Colour::SurfaceRaised);
        let status = rect(spec(), WIDE, theme, "palette-status");
        near(
            img.at(x + w - 6.0, status[1] + status[3] / 2.0),
            raised,
            &format!("the card {name}"),
        );
        let _ = (y, h);
        // The first row is highlighted: `control`; the one under it is not.
        let first = rect(spec(), WIDE, theme, "option-tool-select");
        near(
            img.at(first[0] + first[2] - 6.0, first[1] + first[3] / 2.0),
            srgb8(theme, Colour::Control),
            &format!("the highlighted row {name}"),
        );
        let second = rect(spec(), WIDE, theme, "option-tool-frame");
        near(
            img.at(second[0] + second[2] - 6.0, second[1] + second[3] / 2.0),
            raised,
            &format!("a row that is not highlighted {name}"),
        );
        // Undo cannot run in an empty file: its label is drawn at the disabled opacity, so its ink is nearer the card than a live one's.
        let live = rect(spec(), WIDE, theme, "option-tool-rectangle");
        let dead = rect(spec(), WIDE, theme, "option-undo");
        let label = |r: [f32; 4]| [r[0] + 12.0, r[1] + 4.0, 80.0, r[3] - 8.0];
        let (live_ink, dead_ink) = (img.ink(label(live), raised), img.ink(label(dead), raised));
        near(
            live_ink,
            srgb8(theme, Colour::Text),
            &format!("a live label {name}"),
        );
        assert!(
            distance(dead_ink, raised) < 0.75 * distance(live_ink, raised),
            "{name}: the label that cannot run ({dead_ink:?}) is not dimmer than one that can ({live_ink:?})"
        );
    }
}
