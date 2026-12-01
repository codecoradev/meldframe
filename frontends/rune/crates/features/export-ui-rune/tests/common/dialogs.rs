//! What the dialog tests share: a file with a frame, a card and a text, a dialog opened on it, and the text under an element.

use super::live::*;
use super::*;
use meldframe_io_core::Saved;
use meldframe_ui_rune::bound::Theme;

pub fn file() -> Vec<meldframe_protocol::Node> {
    vec![
        frame("f1", "Landing", 600.0, 400.0),
        card("r1", "f1"),
        text_node("t1", "f1", "Hero Title"),
    ]
}

pub fn opened_with(adapters: Adapters) -> LiveRt {
    let mut rt = live_with(Theme::Dark, file(), adapters);
    select(&mut rt, &["f1"]);
    press(&mut rt, "export-html");
    rt
}

pub fn opened() -> LiveRt {
    opened_with(memory(Ok(()), Ok(Saved::Done)))
}

pub fn dialog_html(rt: &LiveRt) -> String {
    rt.state
        .app
        .state()
        .export
        .dialog
        .clone()
        .expect("a dialog")
        .html
}

/// The text under the element keyed `key`, or none.
pub fn under(rt: &LiveRt, key: &str) -> Option<String> {
    let all = rt.elements();
    let parent = all.iter().position(|e| e.key.as_deref() == Some(key))?;
    all.iter()
        .find(|e| e.parent == Some(parent) && e.text.is_some())
        .and_then(|e| e.text.clone())
}

/// Every text under the element keyed `key`, in order.
pub fn texts_under(rt: &LiveRt, key: &str) -> Vec<String> {
    let all = rt.elements();
    let parent = all
        .iter()
        .position(|e| e.key.as_deref() == Some(key))
        .expect("the element");
    let mut inside = vec![parent];
    let mut out = Vec::new();
    for (i, e) in all.iter().enumerate().skip(parent + 1) {
        if e.parent.is_some_and(|p| inside.contains(&p)) {
            inside.push(i);
            out.extend(e.text.clone());
        }
    }
    out
}
