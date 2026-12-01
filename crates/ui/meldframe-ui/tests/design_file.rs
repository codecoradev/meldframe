//! U4: the tokens module equals the design file. `DESIGN.md` lists every token as `key = value` between two markers; the
//! web tokens are held equal to the same block by `packages/web-tokens/src/design-file.test.ts`, so the Rust and the web
//! tables agree through it.

use meldframe_ui::tokens;
use std::collections::BTreeMap;
use std::fs;

/// Hex colours compare without case; every other value compares as written.
fn norm(v: &str) -> String {
    if v.starts_with('#') {
        v.to_lowercase()
    } else {
        v.to_owned()
    }
}

fn design_tokens() -> Vec<(String, String)> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../DESIGN.md");
    let text = fs::read_to_string(path).expect("DESIGN.md is at the repository root");
    let start = text
        .find("<!-- tokens:start -->")
        .expect("the token block starts");
    let end = text
        .find("<!-- tokens:end -->")
        .expect("the token block ends");
    assert!(end > start);
    text[start..end]
        .lines()
        .filter_map(|line| line.split_once(" = "))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect()
}

#[test]
fn the_design_file_has_no_duplicate_key() {
    let keys: Vec<String> = design_tokens().into_iter().map(|(k, _)| k).collect();
    let mut sorted = keys.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), keys.len());
    assert!(keys.len() > 100, "the block has {} keys", keys.len());
}

/// The comparison below goes through a map, which keeps the last of two equal keys and so cannot see a role or a scale entry
/// written twice in `tokens.rs`: the list itself is checked here.
#[test]
fn the_tokens_module_has_no_duplicate_key() {
    let keys: Vec<String> = tokens::all().into_iter().map(|(k, _)| k).collect();
    let mut seen = std::collections::BTreeSet::new();
    let twice: Vec<&String> = keys.iter().filter(|k| !seen.insert(k.as_str())).collect();
    assert!(twice.is_empty(), "written twice in tokens.rs: {twice:?}");
    assert!(keys.len() > 100, "the module lists {} keys", keys.len());
}

#[test]
fn the_tokens_module_lists_exactly_the_keys_of_the_design_file() {
    let want: BTreeMap<_, _> = design_tokens().into_iter().collect();
    let got: BTreeMap<_, _> = tokens::all().into_iter().collect();
    let missing: Vec<_> = want.keys().filter(|k| !got.contains_key(*k)).collect();
    let extra: Vec<_> = got.keys().filter(|k| !want.contains_key(*k)).collect();
    assert!(
        missing.is_empty(),
        "in DESIGN.md and not in tokens.rs: {missing:?}"
    );
    assert!(
        extra.is_empty(),
        "in tokens.rs and not in DESIGN.md: {extra:?}"
    );
}

#[test]
fn every_token_has_the_value_of_the_design_file() {
    let want: BTreeMap<_, _> = design_tokens().into_iter().collect();
    let wrong: Vec<String> = tokens::all()
        .into_iter()
        .filter(|(k, v)| want.get(k).map(|w| norm(w)) != Some(norm(v)))
        .map(|(k, v)| format!("{k}: tokens.rs has {v}, DESIGN.md has {:?}", want.get(&k)))
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn the_roles_a_plain_colour_names_are_hex_in_both_themes() {
    for role in tokens::Colour::ALL {
        for theme in tokens::Theme::ALL {
            let v = role.value(theme);
            assert!(
                v.len() == 7 && v.starts_with('#') && v[1..].bytes().all(|b| b.is_ascii_hexdigit()),
                "{} {v}",
                role.name()
            );
        }
    }
}
