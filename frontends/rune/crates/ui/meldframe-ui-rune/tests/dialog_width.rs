//! `controls::Dialog::width`: a panel is as wide as it is asked, and as wide as the kit makes it when it is not asked.

use meldframe_ui_rune::bound::{self, Theme};
use meldframe_ui_rune::controls::{Dialog, mount};
use rune::{Cx, El, Env, Runtime, col, text};

struct Width(Option<f32>);

fn page(w: &Width, cx: &mut Cx<Width>) -> El {
    let kit = bound::kit(Theme::Dark);
    let mut dialog = Dialog::new("wide", "A wide table")
        .open(true)
        .child(text("A body"));
    if let Some(width) = w.0 {
        dialog = dialog.width(width);
    }
    let mut layer = Vec::new();
    dialog.build(&kit, &mut layer);
    mount(cx, &kit, col(), layer)
}

fn panel(width: Option<f32>) -> f32 {
    let mut rt = Runtime::new(Width(width), page, (1000.0, 700.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("wide-dialog"))
        .expect("the dialog's panel")
        .rect[2]
}

#[test]
fn a_dialog_is_as_wide_as_it_is_asked_and_as_wide_as_the_kit_makes_it_when_it_is_not() {
    let kits = panel(None);
    assert!(kits > 0.0);
    assert_eq!(panel(Some(700.0)), 700.0);
    assert_eq!(panel(Some(300.0)), 300.0);
    assert_ne!(kits, 700.0, "the kit's own width is not the asked one");
}
