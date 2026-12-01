//! There is one place that turns a token into a Rune value (E8.3.1, U4): `meldframe_ui_rune::bound`. A view crate, the canvas
//! overlay and the desktop shell read their colours, sizes and strokes from it, and none of them reads Rune's own theme or its
//! scales (`rune::tok`), which would be a second palette that the token table does not rule.

use std::fs;
use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("a source directory").flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_view_code_reads_rune_s_own_theme_or_scales() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut files = Vec::new();
    for dir in [
        "crates/ui/meldframe-ui-rune/src",
        "crates/features/canvas-ui-rune/src",
        "apps/desktop/src",
    ] {
        sources(&root.join(dir), &mut files);
    }
    assert!(files.len() > 10, "the scan found {} files", files.len());
    let mut found = Vec::new();
    for file in &files {
        let text = fs::read_to_string(file).expect("a source file");
        for (n, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            for banned in [
                "rune::tok",
                "tok::theme",
                "colours()",
                "type_::",
                "DISABLED_OPACITY",
                "OVERLAY_STROKE",
            ] {
                if code.contains(banned) {
                    found.push(format!(
                        "{}:{}: {banned}",
                        file.strip_prefix(&root).unwrap().display(),
                        n + 1
                    ));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "a second place for a design value: {found:#?}"
    );
}
