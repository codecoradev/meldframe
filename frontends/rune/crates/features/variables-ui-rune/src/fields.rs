//! The fields of the panel as the app layer shows them: the key and the text of each, so that the view state keeps an edit for each in step.

use crate::keys;
use crate::words::{display, shown_value};
use meldframe_app_model::AppState;

/// The fields of the panel as the app layer shows them: the search, and the value of each listed variable in the mode its collection is on.
pub(crate) fn fields(state: &AppState) -> Vec<(String, String)> {
    let drafts = &state.manage.drafts;
    let mut out = vec![
        (keys::SEARCH.to_owned(), state.variables.query.clone()),
        (
            keys::draft_key("collection"),
            drafts.collection.text.clone(),
        ),
        (keys::draft_key("mode"), drafts.mode.text.clone()),
        (keys::draft_key("variable"), drafts.variable.text.clone()),
    ];
    if let Some(r) = &state.manage.rename {
        out.push(("rename".to_owned(), r.text.clone()));
    }
    for c in &state.variables.collections {
        for v in &c.variables {
            if let Some(val) = shown_value(c, &v.values) {
                out.push((keys::value(&v.id, &val.mode), display(val)));
            }
        }
    }
    out
}
