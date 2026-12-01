//! The words of the panel against the `_Avoid_` terms of `GLOSSARY.md` (`meldframe_ui_rune::gallery::glossary` reads them from the glossary):
//! every text, label and description of every state that has a golden and of a list cut at the cap, and each table of words that can be
//! reached without drawing. What this does not reach: a word that only a state no test draws would put on the screen.

mod common;

use common::states::{cut, states};
use meldframe_ui_rune::bound::Theme;
use meldframe_ui_rune::gallery::glossary::assert_none_avoided;
use meldframe_ui_rune::gallery::words::visible_words;
use variables_ui_rune::{MODE_HINT, count_line, empty_line, field_label, type_label};

#[test]
fn no_text_of_any_state_with_a_golden_or_of_a_cut_list_is_a_term_the_glossary_avoids() {
    let mut seen = 0;
    let mut all = states(Theme::Dark);
    all.push(("cut".into(), cut(203, Theme::Dark)));
    for (name, rt) in all {
        let words = visible_words(&rt);
        assert!(!words.is_empty(), "{name} drew no words");
        seen += words.len();
        assert_none_avoided(words.iter().map(String::as_str), &[]);
    }
    assert!(seen > 400, "the scan found the words of the states: {seen}");
}

#[test]
fn no_word_of_a_table_of_words_is_a_term_the_glossary_avoids() {
    use meldframe_app::BindField;
    use meldframe_protocol::VarType;
    let mut all: Vec<String> = vec![MODE_HINT.to_owned()];
    for kind in [VarType::Color, VarType::Number] {
        all.push(type_label(kind).to_owned());
    }
    for f in [BindField::Fill, BindField::Radius, BindField::Opacity] {
        all.push(field_label(f).to_owned());
    }
    let panel = common::window(Theme::Dark)
        .state
        .app
        .state()
        .variables
        .clone();
    all.push(count_line(&panel));
    let mut empty = panel.clone();
    empty.total = 0;
    all.extend(empty_line(&empty).map(str::to_owned));
    empty.total = 3;
    empty.matched = 0;
    all.extend(empty_line(&empty).map(str::to_owned));
    // The words of the manage view's forms: every refusal of a name for each kind, the warning, the rule and the summary.
    use meldframe_app::{ManageLimits, NameError, NameWarning, VariableEntity};
    let limits = ManageLimits::default();
    for kind in [
        VariableEntity::Collection,
        VariableEntity::Mode,
        VariableEntity::Variable,
    ] {
        for e in [
            NameError::Empty,
            NameError::Hidden,
            NameError::TooLong,
            NameError::NotPath,
            NameError::Duplicate,
        ] {
            all.push(variables_ui_rune::name_error(kind, e, &limits));
        }
        all.push(variables_ui_rune::name_warning(kind, NameWarning::Same));
    }
    // The rename's hints, what changed under the field, the question before every kind of removal.
    use meldframe_app::{ManageTarget, Removal};
    for kind in [
        VariableEntity::Collection,
        VariableEntity::Mode,
        VariableEntity::Variable,
    ] {
        all.push(variables_ui_rune::rename_hint(kind, true));
        all.push(variables_ui_rune::rename_hint(kind, false));
    }
    all.extend(variables_ui_rune::moved_words("a", "b"));
    let target = |n: usize| match n {
        0 => ManageTarget::Collection { id: "c".into() },
        1 => ManageTarget::Mode {
            collection: "c".into(),
            id: "m".into(),
        },
        _ => ManageTarget::Variable { id: "v".into() },
    };
    for n in 0..3 {
        for (detach, uses) in [(false, 0), (true, 1), (true, 2)] {
            let r = Removal {
                target: target(n),
                name: "x".into(),
                detach,
                uses,
                variables: 2,
            };
            let w = variables_ui_rune::removal_words(&r);
            all.extend([w.text, w.confirm.to_owned()]);
        }
    }
    all.push(variables_ui_rune::NAME_RULE_WORDS.to_owned());
    all.push(variables_ui_rune::summary(&panel.collections[0], &panel));
    assert!(all.len() >= 52, "{all:?}");
    assert_none_avoided(all.iter().map(String::as_str), &[]);
}
