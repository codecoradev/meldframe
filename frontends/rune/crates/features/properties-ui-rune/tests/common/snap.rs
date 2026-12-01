//! The panel rendered to a PNG by Rune's headless renderer (SwiftShader where `VK_ICD_FILENAMES` names it), for what the tree cannot
//! say. The pixels are that adapter's: a test reads a few of them with a tolerance and keeps no PNG.

use super::{OWN, Shown, nodes, view};
use meldframe_app::{Action, App, Property};
use meldframe_ui_rune::bound::Theme;
use properties_ui_rune::PanelUi;
use rune::AppSpec;
use std::cell::RefCell;
use std::path::Path;

/// The file, the selection, the theme, the layout flag and the properties set on the first selected node.
type Scene = (String, Vec<String>, Theme, bool, Vec<Property>);

thread_local! {
    static SCENE: RefCell<Option<Scene>> = const { RefCell::new(None) };
}

fn init() -> Shown {
    let (file, select, theme, laid, props) =
        SCENE.with(|s| s.borrow().clone()).expect("a scene was set");
    let mut app = App::new(OWN, "test", 1, nodes(&file), 0).expect("the file loads");
    app.dispatch(Action::Connected { now_ms: 0 });
    app.set_layout_on_canvas(laid);
    app.dispatch(Action::Select {
        ids: select.clone(),
    });
    for property in props {
        app.dispatch(Action::SetProperty {
            id: select[0].clone(),
            property,
        });
    }
    let mut ui = PanelUi::new();
    ui.sync(app.state().properties.as_ref());
    Shown {
        app,
        ui,
        theme,
        props_override: None,
        sent: Vec::new(),
    }
}

/// The RGB of the pixels of a render, and its width.
pub struct Shot {
    width: usize,
    rgba: Vec<u8>,
}

impl Shot {
    pub fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let i = (y as usize * self.width + x as usize) * 4;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]].map(f32::from)
    }
}

/// Whether a Vulkan adapter is named; without one a pixel test prints SKIPPED, as the kit's does (`MELDFRAME_REQUIRE_GPU` makes it a failure).
pub fn has_adapter() -> bool {
    if std::env::var_os("VK_ICD_FILENAMES").is_some() {
        return true;
    }
    assert!(
        std::env::var_os("MELDFRAME_REQUIRE_GPU").is_none(),
        "MELDFRAME_REQUIRE_GPU is set and no adapter is named"
    );
    eprintln!("SKIPPED: VK_ICD_FILENAMES names no adapter");
    false
}

pub fn shot(file: &str, select: &[&str], theme: Theme, laid: bool) -> Shot {
    shot_set(file, select, theme, laid, Vec::new())
}

/// The render after `props` were set on the first selected node.
pub fn shot_set(
    file: &str,
    select: &[&str],
    theme: Theme,
    laid: bool,
    props: Vec<Property>,
) -> Shot {
    rune::text::set_system_fonts(false);
    SCENE.set(Some((
        file.to_owned(),
        select.iter().map(|s| (*s).to_owned()).collect(),
        theme,
        laid,
        props,
    )));
    let path = Path::new(&std::env::temp_dir()).join(format!(
        "meldframe-properties-{}-{}.png",
        std::process::id(),
        theme.name()
    ));
    let argv = [
        "--snap".to_owned(),
        path.display().to_string(),
        "--size".to_owned(),
        "288x2600".to_owned(),
        "--scale".to_owned(),
        "1".to_owned(),
    ];
    rune::App::new(AppSpec::new(
        "Meldframe properties",
        (288.0, 2600.0),
        init,
        view,
    ))
    .args(argv)
    .try_run()
    .map_err(|e| format!("{e:?}"))
    .expect("the headless render runs");
    let decoder = png::Decoder::new(std::fs::File::open(&path).expect("the png"));
    let mut reader = decoder.read_info().expect("a png");
    let mut rgba = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut rgba).expect("a frame");
    std::fs::remove_file(&path).ok();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    Shot {
        width: info.width as usize,
        rgba,
    }
}
