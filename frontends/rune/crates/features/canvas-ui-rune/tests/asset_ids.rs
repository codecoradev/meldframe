//! What `LoadedAssets` does with an id and a code it did not choose (rule U9): an id of a file that is not an asset id is never
//! asked for, whatever the file holds, and a code the host hands back is made safe and capped before anything reads it. The web
//! cache does the same (`packages/web-assets`, `isAssetId`: an invalid id is `failed` with the code `invalid` and never fetched).

use canvas_ui_rune::{AssetState, Assets, LoadedAssets};

const GOOD: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn failed_with(state: AssetState, code: &str) -> bool {
    matches!(state, AssetState::Failed(c) if c == code)
}

#[test]
fn an_id_that_is_not_an_asset_id_is_failed_as_invalid_and_never_asked_for() {
    let assets = LoadedAssets::default();
    let long = "a".repeat(1_000_000);
    for bad in [
        "../x",
        "",
        "aaaa",
        &GOOD.to_uppercase(),
        &format!("{GOOD}0"),
        "\u{202E}0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde",
        &long,
    ] {
        assert!(
            failed_with(assets.state(bad), "invalid"),
            "{:?} is not an asset id",
            bad.chars().take(20).collect::<String>()
        );
    }
    assert!(
        assets.take_wanted().is_empty(),
        "no invalid id is handed to a loader"
    );
    // A good id is asked for, once, as before.
    assert!(matches!(assets.state(GOOD), AssetState::Loading));
    assert_eq!(assets.take_wanted(), [GOOD]);
}

#[test]
fn what_is_kept_and_shown_of_invalid_ids_is_bounded_and_safe() {
    let assets = LoadedAssets::default();
    let long = "a".repeat(1_000_000);
    assert!(failed_with(assets.state(&long), "invalid"));
    assert!(failed_with(assets.state("\u{202E}x\u{200B}y"), "invalid"));
    let problems = assets.problems();
    assert_eq!(problems.len(), 2);
    for (id, code) in &problems {
        assert_eq!(code, "invalid");
        assert!(id.chars().count() <= 64, "an id is shown cut: {}", id.len());
        assert!(
            !id.chars().any(|c| matches!(c, '\u{202E}' | '\u{200B}')),
            "hidden characters are removed from what is shown"
        );
    }
    assert!(problems.iter().any(|(id, _)| id == "xy"));
    // A file that holds many invalid ids does not grow the host's memory without end.
    for k in 0..10_000 {
        assets.state(&format!("not-an-id-{k}"));
    }
    assert!(
        assets.problems().len() <= 32,
        "the invalid ids kept for the report are capped, not one for each id of the file"
    );
    assert!(assets.take_wanted().is_empty());
}

#[test]
fn a_host_cannot_settle_an_id_that_is_not_an_asset_id_and_a_good_one_stays_as_it_was() {
    let assets = LoadedAssets::default();
    let before = assets.version();
    assets.failed("../x", "asset_unreadable");
    assets.missing("../x", "asset_not_found");
    assets.ready("../x", 1, 1, vec![0, 0, 0, 255]);
    assert_eq!(assets.version(), before, "an invalid id changes no state");
    assert!(assets.problems().is_empty());
    assets.failed(GOOD, "asset_unreadable");
    assert!(failed_with(assets.state(GOOD), "asset_unreadable"));
    assert_eq!(
        assets.problems(),
        [(GOOD.to_owned(), "asset_unreadable".to_owned())]
    );
}

#[test]
fn a_code_from_the_host_is_made_safe_and_capped_before_it_is_stored() {
    let assets = LoadedAssets::default();
    let other = "f".repeat(64);
    assets.failed(
        GOOD,
        &format!("bad\u{202E}code\u{200B}{}", "x".repeat(1_000_000)),
    );
    assets.missing(&other, "\u{202E}\u{200B}asset_not_found");
    let problems = assets.problems();
    assert_eq!(problems.len(), 2);
    let (_, long) = problems.iter().find(|(id, _)| id == GOOD).unwrap();
    assert!(
        long.starts_with("badcodexxx") && long.chars().count() <= 64,
        "{}",
        long.len()
    );
    assert!(!long.contains('\u{202E}') && !long.contains('\u{200B}'));
    let (_, plain) = problems.iter().find(|(id, _)| *id == other).unwrap();
    assert_eq!(plain, "asset_not_found");
    assert!(matches!(assets.state(&other), AssetState::Missing(c) if c == "asset_not_found"));
}
