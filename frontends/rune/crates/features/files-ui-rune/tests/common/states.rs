//! The states that have a golden, built once for the goldens and the glossary scan.

use super::*;
use meldframe_app::FilesAnswer;
use meldframe_ui_rune::bound::Theme;

/// The body of an error answer of the server.
pub fn error(code: &str) -> String {
    json!({ "error": { "code": code, "message": "words for a developer", "retryable": false } })
        .to_string()
}

pub fn three() -> Vec<Value> {
    vec![
        file(3, Some("Landing page"), T),
        file(2, None, T - 90 * MIN),
        file(1, Some("Onboarding flow"), T - 3000 * MIN),
    ]
}

pub fn states(theme: Theme) -> Vec<(&'static str, Rt)> {
    let mut out = Vec::new();

    let mut rt = window(theme);
    op(&mut rt, FilesOp::Show {});
    rest(&mut rt);
    out.push(("loading", rt));

    let mut rt = window(theme);
    open_with(&mut rt, Vec::new());
    rest(&mut rt);
    out.push(("empty", rt));

    let mut rt = window(theme);
    op(&mut rt, FilesOp::Show {});
    answer(
        &mut rt,
        FilesAnswer::Page {
            after: None,
            status: 500,
            body: error("unavailable"),
        },
    );
    rest(&mut rt);
    out.push(("failed", rt));

    let mut rt = window(theme);
    op(&mut rt, FilesOp::Show {});
    answer(
        &mut rt,
        FilesAnswer::Page {
            after: None,
            status: 401,
            body: error("unauthenticated"),
        },
    );
    rest(&mut rt);
    out.push(("signed-out", rt));

    let mut rt = window(theme);
    open_with(&mut rt, three());
    rest(&mut rt);
    out.push(("list", rt));

    let mut rt = window(theme);
    op(&mut rt, FilesOp::Show {});
    page(&mut rt, None, three(), Some("1700000000000:f_x"));
    rest(&mut rt);
    out.push(("list-more", rt));

    let mut rt = window(theme);
    open_with(&mut rt, three());
    op(&mut rt, FilesOp::SetCurrent { id: Some(fid(3)) });
    rest(&mut rt);
    out.push(("list-current", rt));

    let mut rt = window(theme);
    open_with(&mut rt, three());
    op(&mut rt, FilesOp::StartRename { id: fid(3) });
    rest(&mut rt);
    out.push(("renaming", rt));

    let mut rt = window(theme);
    open_with(&mut rt, three());
    op(&mut rt, FilesOp::AskDelete { id: fid(3) });
    rest(&mut rt);
    out.push(("question", rt));

    let mut rt = window(theme);
    open_with(&mut rt, three());
    op(&mut rt, FilesOp::Create { title: None });
    answer(
        &mut rt,
        FilesAnswer::Created {
            status: 409,
            body: error("files_full"),
        },
    );
    rest(&mut rt);
    out.push(("refused", rt));

    let mut rt = window(theme);
    open_with(&mut rt, three());
    op(&mut rt, FilesOp::SetCurrent { id: Some(fid(3)) });
    op(&mut rt, FilesOp::Deleted {});
    page(&mut rt, None, three(), None);
    rest(&mut rt);
    out.push(("gone-deleted", rt));

    let mut rt = window(theme);
    open_with(&mut rt, three());
    op(&mut rt, FilesOp::SetCurrent { id: Some(fid(3)) });
    op(&mut rt, FilesOp::Replaced {});
    page(&mut rt, None, three(), None);
    rest(&mut rt);
    out.push(("gone-replaced", rt));

    out
}
