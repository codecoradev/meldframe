//! The accessibility and the keyboard of the Activity panel, from the element tree and the accessibility tree: every control has a
//! name and a hit area of 24 points or more, Tab goes down the controls in the order of the page, Space and Return press them, and the
//! count on the Activity tab says when it is not known.
//!
//! Not asserted: the ring's look (the tree says it shows, the pixels are the kit's), and what a screen reader says.

mod common;

use common::*;
use meldframe_ui_rune::bound::{self, Theme};
use meldframe_ui_rune::controls::{Tab, Tabs};
use rune::{Env, Runtime, el};

fn busy() -> Rt {
    window(Theme::Dark, fixtures::busy())
}

#[test]
fn every_control_has_a_name_a_role_and_a_hit_area_of_24_points_or_more() {
    for theme in Theme::ALL {
        let rt = window(theme, fixtures::busy());
        let tree = rt.accessibility_tree();
        let controls: Vec<_> = rt.elements().into_iter().filter(|e| e.focusable).collect();
        // The controls of the file: three lane headers, the open lane's batches (Show, Revert and the review buttons each may have;
        // Show of batch 1 has no nodes and is no stop), Show older batches and a Restore for each checkpoint.
        let keys: Vec<_> = controls.iter().filter_map(|c| c.key.clone()).collect();
        assert_eq!(
            keys,
            vec![
                lk("lane-head", CLAUDE),
                bk("show", CLAUDE, "b3"),
                bk("revert", CLAUDE, "b3"),
                bk("review-accepted", CLAUDE, "b3"),
                bk("review-unreviewed", CLAUDE, "b3"),
                bk("show", CLAUDE, "b2"),
                bk("revert", CLAUDE, "b2"),
                bk("review-accepted", CLAUDE, "b2"),
                bk("review-needsreview", CLAUDE, "b2"),
                bk("review-needsreview", CLAUDE, "b1"),
                bk("review-unreviewed", CLAUDE, "b1"),
                lk("lane-head", CURSOR),
                lk("lane-head", ADA),
                "older".to_owned(),
                "checkpoint-create".to_owned(),
                ck("restore", "cp3"),
                ck("restore", "cp2"),
                ck("restore", "cp1"),
            ]
        );
        for c in &controls {
            let key = c.key.as_deref().expect("a control has a key");
            assert!(
                c.rect[2] >= 24.0 && c.rect[3] >= 24.0,
                "{theme:?} {key}: {:?}",
                c.rect
            );
            assert_eq!(c.role, "button", "{key}");
            let (_, node) = tree
                .nodes
                .iter()
                .find(|(_, n)| n.author_id() == Some(key))
                .unwrap_or_else(|| panic!("{key} is not in the accessibility tree"));
            assert!(
                node.label().is_some_and(|l| !l.trim().is_empty()),
                "{key} has no name"
            );
        }
    }
}

#[test]
fn tab_goes_down_the_controls_in_the_order_of_the_page() {
    let mut rt = busy();
    let in_tree: Vec<String> = rt
        .elements()
        .into_iter()
        .filter(|e| e.focusable)
        .filter_map(|e| e.key)
        .collect();
    // The first stops, by hand: the first lane, then its first batch (Show, Revert, then the review buttons it may have).
    assert_eq!(
        in_tree[..5],
        [
            lk("lane-head", CLAUDE),
            bk("show", CLAUDE, "b3"),
            bk("revert", CLAUDE, "b3"),
            bk("review-accepted", CLAUDE, "b3"),
            bk("review-unreviewed", CLAUDE, "b3")
        ]
    );
    let mut seen = Vec::new();
    for _ in 0..in_tree.len() {
        key(&mut rt, rune::Key::Tab);
        let on = rt
            .elements()
            .into_iter()
            .find(|e| e.focused)
            .expect("a focus");
        assert!(on.focus_visible, "{:?}: the ring shows", on.key);
        seen.push(on.key.unwrap());
    }
    assert_eq!(seen, in_tree);
}

#[test]
fn space_and_return_both_press_the_buttons_of_the_panel() {
    let mut rt = busy();
    tab_to(&mut rt, &bk("show", CLAUDE, "b3"));
    key(&mut rt, rune::Key::Text(" ".into()));
    key(&mut rt, rune::Key::Enter);
    tab_to(&mut rt, "checkpoint-create");
    key(&mut rt, rune::Key::Text(" ".into()));
    key(&mut rt, rune::Key::Enter);
    let sent = &rt.state.sent;
    assert_eq!(sent.len(), 4, "{sent:?}");
    assert_eq!(sent[0], sent[1], "Space and Return press Show alike");
    assert!(sent[0].contains("SelectBatch") && sent[2].contains("CreateCheckpoint"));
    assert_eq!(sent[2], sent[3], "and Create checkpoint");
}

/// The tabs of the right card as the layout draws them, with the Activity count the panel's helpers give.
fn tabs_view(unreviewed: &Option<u32>, _: &mut rune::Cx<Option<u32>>) -> rune::El {
    let k = bound::shared_kit(Theme::Dark);
    el().child(
        Tabs::new(
            "tabs",
            "Panel sections",
            vec![
                Tab::new("design", "Design"),
                Tab::new("activity", "Activity")
                    .badge(activity_ui_rune::tab_badge(*unreviewed))
                    .badge_label(activity_ui_rune::tab_badge_label(*unreviewed)),
            ],
            "design",
        )
        .build(&k),
    )
}

#[test]
fn the_count_on_the_activity_tab_is_a_number_or_says_it_is_unknown() {
    let name = |unreviewed: Option<u32>| {
        rune::text::set_system_fonts(false);
        let mut rt = Runtime::new(unreviewed, tabs_view, (400.0, 100.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("tab-activity"))
            .and_then(|e| e.label)
            .unwrap()
    };
    assert_eq!(name(Some(3)), "Activity 3 batches to review");
    assert_eq!(name(Some(1)), "Activity 1 batch to review");
    assert_eq!(name(Some(0)), "Activity");
    assert_eq!(name(None), "Activity batches to review: unknown");
}
