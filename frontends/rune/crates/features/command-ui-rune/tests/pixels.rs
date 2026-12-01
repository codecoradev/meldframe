//! What the tree dump of the sheet cannot say, read in the pixels of Rune's headless render (E8.3.10): the card is `surface-raised`
//! and a key chip is `field`, in both themes. The render needs a Vulkan adapter (SwiftShader's, `VK_ICD_FILENAMES`, as in
//! `meldframe-ui-rune`'s `tests/pixels.rs`); without one the test prints SKIPPED, and pull request CI has none. The pixels are that
//! adapter's, so a few are read with a tolerance and no PNG is kept.

use command_ui_rune::Sheet;
use meldframe_app::keys::sheet::{SheetGroup, sheet};
use meldframe_ui_rune::bound::{self, Colour, Theme};
use meldframe_ui_rune::controls::mount;
use meldframe_ui_rune::gallery::{dump_of, snap_spec};
use rune::{AppSpec, Cx, El, Env, Runtime, col};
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

/// The box of the element keyed `key` on the page, from a runtime of the same view.
fn rect(theme: Theme, key: &str) -> [f32; 4] {
    rune::text::set_system_fonts(false);
    let mut rt = Runtime::new(
        Page {
            theme,
            groups: sheet(false, true),
        },
        view,
        SIZE,
        Env::new(theme == Theme::Dark, 1.0),
    );
    for _ in 0..4 {
        rt.frame(0.0);
    }
    let d = dump_of(&rt);
    let e = d["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["key"] == key)
        .unwrap_or_else(|| panic!("no {key}"));
    let r: Vec<f32> = e["rect"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap() as f32)
        .collect();
    [r[0], r[1], r[2], r[3]]
}

#[test]
fn the_card_is_surface_raised_and_a_key_chip_is_field_in_both_themes() {
    if !software() {
        return;
    }
    for theme in Theme::ALL {
        THEME.set(Some(theme));
        let path = std::env::temp_dir().join(format!(
            "meldframe-sheet-{}-{}.png",
            std::process::id(),
            theme.name()
        ));
        snap_spec(AppSpec::new("sheet", SIZE, init, view), &path).expect("the render runs");
        let mut reader = png::Decoder::new(std::fs::File::open(&path).unwrap())
            .read_info()
            .unwrap();
        let mut rgba = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut rgba).unwrap();
        // `MELDFRAME_SNAP_DIR=<dir>` keeps the render to look at.
        if let Some(dir) = std::env::var_os("MELDFRAME_SNAP_DIR") {
            std::fs::copy(
                &path,
                std::path::Path::new(&dir).join(format!("sheet-{}.png", theme.name())),
            )
            .ok();
        }
        std::fs::remove_file(&path).ok();
        let at = |x: f32, y: f32| {
            let i = (y as usize * info.width as usize + x as usize) * 4;
            [rgba[i], rgba[i + 1], rgba[i + 2]].map(f32::from)
        };
        let [x, y, _, h] = rect(theme, "sheet");
        near(
            at(x + 3.0, y + h / 2.0),
            srgb8(theme, Colour::SurfaceRaised),
            &format!("the card {}", theme.name()),
        );
        // The first chip: Option key labels are written "V" for the Select tool; its fill is inside its hairline edge.
        let [cx, cy, cw, ch] = rect(theme, "key-V");
        near(
            at(cx + cw / 2.0, cy + 2.0),
            srgb8(theme, Colour::Field),
            &format!("a key chip {}", theme.name()),
        );
        let _ = ch;
    }
}
