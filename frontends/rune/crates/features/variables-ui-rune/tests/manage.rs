//! The manage view on the data of the real app layer, with no window: it is open by app state and shows the collections, and its form
//! that adds a collection sends its text as it is typed, shows the check the app layer makes of it in the field, and adds on Return only
//! when the name can be sent. The collection chosen and its modes and variables are in `tests/manage_detail.rs`.

mod common;

use common::*;
use meldframe_app::{Action, ManageOp};
use meldframe_ui_rune::bound::Theme;
use rune::Key;
use serde_json::json;
use variables_ui_rune::keys;

fn opened() -> Rt {
    let mut rt = window(Theme::Dark);
    widen(&mut rt);
    act(
        &mut rt,
        Action::Manage {
            op: ManageOp::Open {},
        },
    );
    rt.state.sent.clear();
    rt
}

fn sent(rt: &Rt) -> Vec<serde_json::Value> {
    sent_json(rt)
}

#[test]
fn the_view_is_open_when_the_app_layer_says_so_with_its_collections_and_the_one_chosen_is_on() {
    let mut rt = window(Theme::Dark);
    widen(&mut rt);
    assert!(element(&rt, "manage").is_none(), "closed");
    act(
        &mut rt,
        Action::Manage {
            op: ManageOp::Open {},
        },
    );
    assert!(element(&rt, "manage").is_some());
    assert_eq!(
        a11y(&rt, "manage-dialog-dialog")["name"],
        "Manage variables"
    );
    assert_eq!(
        text(&rt, &keys::collection("manage-collection-counts", "c1")).as_deref(),
        Some("5 variables \u{b7} 2 modes")
    );
    assert_eq!(
        text(&rt, &keys::collection("manage-collection-counts", "c2")).as_deref(),
        Some("1 variable \u{b7} 1 mode")
    );
    assert!(has_state(
        &rt,
        &keys::collection("manage-collection", "c1"),
        "checked"
    ));
    act(
        &mut rt,
        Action::Manage {
            op: ManageOp::Close {},
        },
    );
    assert!(element(&rt, "manage").is_none(), "closed again");
}

#[test]
fn choosing_a_collection_asks_for_it_and_the_choice_follows_the_app_layer() {
    let mut rt = opened();
    click(&mut rt, &keys::collection("manage-collection", "c2"));
    assert_eq!(
        sent(&rt),
        [json!({"type": "manage", "op": {"type": "choose", "id": "c2"}})]
    );
    assert!(has_state(
        &rt,
        &keys::collection("manage-collection", "c2"),
        "checked"
    ));
    assert!(!has_state(
        &rt,
        &keys::collection("manage-collection", "c1"),
        "checked"
    ));
}

#[test]
fn the_name_of_a_new_collection_is_sent_as_it_is_typed_and_checked_in_the_field_before_anything_is_added()
 {
    let mut rt = opened();
    let field = "manage-new-collection";
    assert_eq!(
        text(&rt, "manage-note-collection").as_deref(),
        Some(
            "Use lowercase letters, digits and single hyphens, with / between the parts, such as color/brand-500."
        )
    );
    enter(&mut rt, field, "Bad Name");
    assert_eq!(
        sent(&rt).last().unwrap(),
        &json!({"type": "manage", "op": {"type": "setDraft", "form": "collection", "text": "Bad Name"}})
    );
    assert_eq!(shown(&rt, field), "Bad Name");
    // The app layer says it is no path: the field says so, Add is off, and Return sends nothing more.
    assert!(
        rt.elements().iter().any(|e| e
            .text
            .as_deref()
            .is_some_and(|t| t.starts_with("Use lowercase letters"))
            && e.path.contains(&format!("/{field}/"))),
        "the refusal is in the field"
    );
    assert!(has_state(&rt, "manage-add-collection", "disabled"));
    let before = rt.state.sent.len();
    press_key(&mut rt, Key::Enter);
    assert_eq!(rt.state.sent.len(), before, "nothing was added");
    // A name that fits: Return adds once, the app layer makes the collection and empties the form.
    enter(&mut rt, field, "color");
    assert!(!has_state(&rt, "manage-add-collection", "disabled"));
    press_key(&mut rt, Key::Enter);
    assert_eq!(
        sent(&rt).last().unwrap(),
        &json!({"type": "createCollection", "name": "color"})
    );
    assert_eq!(
        rt.state
            .sent
            .iter()
            .filter(|a| matches!(a, Action::CreateCollection { .. }))
            .count(),
        1
    );
    assert_eq!(rt.state.app.state().variables.collections.len(), 3);
    assert_eq!(shown(&rt, field), "", "the form starts again");
}

#[test]
fn leaving_the_field_adds_nothing() {
    let mut rt = opened();
    enter(&mut rt, "manage-new-collection", "color");
    click(&mut rt, "manage-collections-title");
    assert!(
        !rt.state
            .sent
            .iter()
            .any(|a| matches!(a, Action::CreateCollection { .. }))
    );
    assert_eq!(rt.state.app.state().variables.collections.len(), 2);
}

#[test]
fn every_control_of_the_open_view_has_a_name_a_role_and_a_hit_area_of_24_or_more_in_both_themes() {
    for theme in [Theme::Dark, Theme::Light] {
        let mut rt = window(theme);
        widen(&mut rt);
        act(
            &mut rt,
            Action::Manage {
                op: ManageOp::Open {},
            },
        );
        // The dialog takes the focus, so the page under it has no stop: what Tab can reach is the dialog's.
        // Two collections and the field that names a new one: its Add button is off while the name is empty, and takes no focus.
        assert_eq!(check_controls(&rt, "manage"), 3);
    }
}

#[test]
fn a_search_that_narrows_the_list_is_said_and_cleared_with_a_button_and_opening_the_view_clears_it()
{
    let mut rt = window(Theme::Dark);
    widen(&mut rt);
    act(&mut rt, Action::SetVariablesQuery { query: "bg".into() });
    act(
        &mut rt,
        Action::Manage {
            op: ManageOp::Open {},
        },
    );
    assert_eq!(
        rt.state.app.state().variables.query,
        "",
        "the app layer clears the search when the view opens"
    );
    assert!(element(&rt, "manage-partial").is_none());
    // A search typed since says that the counts are partial, and the button clears it.
    act(&mut rt, Action::SetVariablesQuery { query: "ro".into() });
    assert_eq!(
        text(&rt, "text").as_deref(),
        Some(
            "The search of the Variables panel narrows this list, so the counts cover only what it matches."
        )
    );
    rt.state.sent.clear();
    click(&mut rt, "manage-clear-search");
    assert_eq!(
        sent_json(&rt),
        [json!({"type": "setVariablesQuery", "query": ""})]
    );
    assert!(element(&rt, "manage-partial").is_none());
}

/// A known gap, pinned so that a fix shows: Rune's `Dialog` sets the size of its close button to 20 by 20 in its own source (`overlays/dialog.rs`),
/// under the 24 by 24 a hit area has to have (DESIGN.md 5.1), and `controls::Dialog` has no way to change it. Escape and a press on the scrim
/// close the dialog too. When this fails the button was made larger: take the exception out of `check_controls`.
#[test]
fn the_close_button_of_a_kit_dialog_is_20_points_which_is_a_known_gap() {
    let mut rt = window(Theme::Dark);
    widen(&mut rt);
    act(
        &mut rt,
        Action::Manage {
            op: ManageOp::Open {},
        },
    );
    let close = rt
        .elements()
        .into_iter()
        .find(|e| e.path.ends_with("-dialog/header/close"))
        .expect("the close button");
    assert_eq!((close.rect[2], close.rect[3]), (20.0, 20.0));
    assert_eq!(close.label.as_deref(), Some("Close"));
}

/// The refusal of a name is said once, in the field, and not again under it.
#[test]
fn the_refusal_of_a_name_is_said_once() {
    let mut rt = opened();
    enter(&mut rt, "manage-new-collection", "Bad Name");
    let form = must(&rt, "manage-form-collection").path;
    let said = rt
        .elements()
        .iter()
        .filter(|e| e.path.starts_with(&format!("{form}/")))
        .filter(|e| {
            e.text
                .as_deref()
                .is_some_and(|t| t.starts_with("Use lowercase letters"))
        })
        .count();
    assert_eq!(said, 1);
}

#[test]
fn return_on_the_add_button_presses_it_once_and_return_in_the_field_adds_once() {
    let mut rt = opened();
    enter(&mut rt, "manage-new-collection", "color");
    // Tab to the Add button: Return presses it, and the field's own Return is not what runs.
    for _ in 0..3 {
        if focused(&rt).and_then(|e| e.key).as_deref() == Some("manage-add-collection") {
            break;
        }
        press_key(&mut rt, Key::Tab);
    }
    assert_eq!(
        focused(&rt).and_then(|e| e.key).as_deref(),
        Some("manage-add-collection")
    );
    press_key(&mut rt, Key::Enter);
    let adds = |rt: &Rt| {
        rt.state
            .sent
            .iter()
            .filter(|a| matches!(a, Action::CreateCollection { .. }))
            .count()
    };
    assert_eq!(adds(&rt), 1);
}

#[test]
fn the_dialog_is_as_wide_as_the_table_gives_it_and_its_body_is_inside_it() {
    let rt = opened();
    let dialog = must(&rt, "manage-dialog-dialog").rect;
    let body = must(&rt, "manage").rect;
    assert_eq!(dialog[2], meldframe_ui_rune::bound::size::ACTIVITY * 2.0);
    assert!(
        body[0] >= dialog[0] && body[0] + body[2] <= dialog[0] + dialog[2] + 0.5,
        "{body:?} in {dialog:?}"
    );
    let pane = must(&rt, "manage-detail-pane").rect;
    assert!(
        pane[0] + pane[2] <= dialog[0] + dialog[2] + 0.5 && pane[2] > 300.0,
        "{pane:?}"
    );
}

#[test]
fn a_file_with_no_collection_says_so_and_a_list_cut_at_the_cap_counts_what_the_file_has() {
    let mut rt = window_with(nodes(FILE), Vec::new(), &[], Theme::Dark);
    widen(&mut rt);
    act(
        &mut rt,
        Action::Manage {
            op: ManageOp::Open {},
        },
    );
    assert_eq!(
        text(&rt, "manage-no-collections").as_deref(),
        Some("This file has no collections yet. Add one to start.")
    );
    // 203 variables: 200 are listed, the count says 203 and the view says that the counts are partial.
    let mut rt = common::states::cut(203, Theme::Dark);
    widen(&mut rt);
    act(
        &mut rt,
        Action::Manage {
            op: ManageOp::Open {},
        },
    );
    assert!(element(&rt, "manage-no-collections").is_none());
    assert_eq!(
        text(&rt, &keys::collection("manage-collection-counts", "c1")).as_deref(),
        Some("203 variables \u{b7} 1 mode")
    );
    assert_eq!(
        text(&rt, "text").as_deref(),
        Some("This file has more variables than the list holds, so some counts are partial.")
    );
    assert!(
        element(&rt, "manage-clear-search").is_none(),
        "no search to clear"
    );
}

#[test]
fn return_with_a_modifier_adds_nothing() {
    let mut rt = opened();
    enter(&mut rt, "manage-new-collection", "color");
    let before = rt.state.sent.len();
    rt.key(rune::KeyEvent {
        key: Key::Enter,
        mods: rune::Mods {
            shift: true,
            ..rune::Mods::default()
        },
    });
    settle(&mut rt);
    assert!(
        !rt.state.sent[before..]
            .iter()
            .any(|a| matches!(a, Action::CreateCollection { .. })),
        "Shift+Return is not Return"
    );
    press_key(&mut rt, Key::Enter);
    assert_eq!(
        rt.state
            .sent
            .iter()
            .filter(|a| matches!(a, Action::CreateCollection { .. }))
            .count(),
        1
    );
}
