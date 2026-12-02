//! The states of the panel that have goldens (`goldens.rs`) and that the glossary scan reads (`glossary.rs`): one place, so that a state
//! added for a golden is scanned too.

use super::*;
use meldframe_app::{Action, BindField, ManageOp, ManageTarget};
use meldframe_ui_rune::bound::Theme;

/// The name of a theme in a golden's file name.
pub fn word(t: Theme) -> &'static str {
    match t {
        Theme::Dark => "dark",
        Theme::Light => "light",
    }
}

/// A collection of one mode, `n` numbers, over the file of `FILE`.
pub fn cut(n: usize, theme: Theme) -> Rt {
    let mut commands = vec![command(
        serde_json::json!({"type": "addCollection", "collection": {"id": "c1", "name": "appearance",
        "modes": [{"id": "light", "name": "Light"}]}}),
    )];
    for i in 0..n {
        commands.push(command(serde_json::json!({"type": "addVariable", "variable": {"id": format!("v{i:03}"), "collection": "c1",
            "name": format!("v{i:03}"), "type": "number", "values": {"light": i}}})));
    }
    window_with(nodes(FILE), commands, &[], theme)
}

/// Every state that has a golden, in both themes: the list, a node selected (the bind buttons), a field bound, the other mode, a search with
/// no match, a file with no variables, and one collection of one mode, and the manage view open.
pub fn states(theme: Theme) -> Vec<(String, Rt)> {
    let mut out = Vec::new();
    let mut add = |name: &str, rt: Rt| out.push((format!("{name}.{}", word(theme)), rt));
    add("list", window(theme));
    add(
        "selected",
        window_with(nodes(FILE), variables(), &["r1"], theme),
    );
    let mut bound = window_with(nodes(FILE), variables(), &["r1"], theme);
    act(
        &mut bound,
        Action::BindProperty {
            id: "r1".into(),
            field: BindField::Opacity,
            variable: Some("fade".into()),
        },
    );
    add("bound", bound);
    let mut dark = window(theme);
    act(
        &mut dark,
        Action::SetMode {
            collection: "c1".into(),
            mode: Some("dark".into()),
        },
    );
    add("mode-dark", dark);
    let mut none = window(theme);
    act(
        &mut none,
        Action::SetVariablesQuery {
            query: "zzz".into(),
        },
    );
    add("no-match", none);
    add("empty", window_with(nodes(FILE), Vec::new(), &[], theme));
    add(
        "one-collection",
        window_with(
            nodes(FILE),
            variables().into_iter().take(6).collect(),
            &[],
            theme,
        ),
    );
    // The manage view open over the panel, in a window wide enough for it.
    let mut manage = window(theme);
    widen(&mut manage);
    act(
        &mut manage,
        Action::Manage {
            op: ManageOp::Open {},
        },
    );
    // A rename in progress with a name the app layer refuses, and the question before a removal of a used variable.
    let mut rename = window(theme);
    widen(&mut rename);
    for op in [
        ManageOp::Open {},
        ManageOp::StartRename {
            target: ManageTarget::Variable { id: "bg".into() },
        },
        ManageOp::SetRenameText { text: "ink".into() },
    ] {
        act(&mut rename, Action::Manage { op });
    }
    add("manage-rename", rename);
    let mut removal = window(theme);
    widen(&mut removal);
    for op in [
        ManageOp::Open {},
        ManageOp::AskRemove {
            target: ManageTarget::Variable { id: "bg".into() },
        },
    ] {
        act(&mut removal, Action::Manage { op });
    }
    add("manage-removal", removal);
    add("manage", manage);
    // The Import variables dialog: empty, with a file read into the field (the note and Import on), a file that was too large, imported with
    // a report, and refused for more than 50 variables.
    add("import-empty", import_open(theme, None));
    let mut file = import_open(theme, None);
    file.update(|s, _| {
        let ticket = s.ui.begin_choose();
        for a in s.ui.file_read(
            ticket,
            variables_ui_rune::FileRead::Text {
                name: "colors.css".into(),
                bytes: 2048,
                text: concat!(":root { --brand-500: #", "112233; }").into(),
            },
        ) {
            s.dispatch(a);
        }
    });
    settle(&mut file);
    add("import-file", file);
    // A file that was too large to read: the reason in the note, in the danger colour, and the field as it was.
    let mut refused = import_open(theme, None);
    refused.update(|s, _| {
        let ticket = s.ui.begin_choose();
        s.ui.file_read(
            ticket,
            variables_ui_rune::FileRead::TooLarge {
                bytes: 2 * 1024 * 1024,
            },
        );
    });
    settle(&mut refused);
    add("import-file-refused", refused);
    add(
        "import-imported",
        import_open(
            theme,
            Some(concat!(":root { --brand-500: #", "112233; --font: Inter; }").into()),
        ),
    );
    let many: String = (0..51).map(|i| format!("--v{i}: {i}px; ")).collect();
    add(
        "import-refused",
        import_open(theme, Some(format!(":root {{ {many} }}"))),
    );
    out
}

/// The Import variables dialog open over the panel, with `text` imported when there is one.
fn import_open(theme: Theme, text: Option<String>) -> Rt {
    let mut rt = window_with(nodes(FILE), Vec::new(), &[], theme);
    widen(&mut rt);
    act(&mut rt, Action::OpenVariablesImport {});
    if let Some(text) = text {
        act(&mut rt, Action::ImportVariables { text });
    }
    rt
}
