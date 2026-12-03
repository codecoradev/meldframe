//! What a screen reader and the keyboard meet in the banners and the toast: the roles of the regions, the name and the hit area of each
//! button, the Tab path and Return and Space.

mod common;

use common::live::*;
use common::*;
use feedback_ui_rune::{Out, Tone, keys};
use meldframe_ui_rune::bound::Theme;

#[test]
fn the_two_regions_are_always_there_the_dangers_as_alerts_and_the_warnings_as_status() {
    let rt = live(Theme::Light, with_frame());
    assert_eq!(element(&rt, keys::ALERTS).expect("alerts").role, "alert");
    assert_eq!(
        element(&rt, keys::STATUSES).expect("statuses").role,
        "status"
    );
    assert_eq!(
        element(&rt, keys::TOAST_REGION).expect("toast region").role,
        "status"
    );
}

#[test]
fn every_button_has_a_name_a_role_and_a_hit_area_of_24_or_more() {
    for (app, key, name) in [
        (offline(with_frame(), 1), keys::RETRY, "Retry now"),
        (diverged(with_frame()), keys::RELOAD, "Reload"),
        (app_over(with_frame()), keys::TOAST_CLOSE, "Dismiss"),
    ] {
        let mut rt = window(Theme::Dark, app);
        update(&mut rt, |s| {
            s.toast.show("Something was refused.", Tone::Warning, s.now)
        });
        let e = element(&rt, key).unwrap_or_else(|| panic!("no {key}"));
        assert_eq!(
            (e.role, e.label.as_deref()),
            ("button", Some(name)),
            "{key}"
        );
        assert!(
            e.rect[2] >= 24.0 && e.rect[3] >= 24.0,
            "{key} is {:?}",
            e.rect
        );
    }
}

#[test]
fn tab_reaches_the_buttons_in_the_order_of_the_page_and_a_banner_with_no_button_has_none_to_reach()
{
    let mut rt = window(Theme::Dark, offline(with_frame(), 0));
    update(&mut rt, |s| {
        s.toast.show("Something was refused.", Tone::Danger, s.now)
    });
    tab_to(&mut rt, keys::TOAST_CLOSE);
    tab_to(&mut rt, keys::RETRY);
    let mut refused = window(Theme::Dark, refused(with_frame(), "client_too_old", ""));
    for _ in 0..3 {
        key(&mut refused, rune::Key::Tab);
        assert_eq!(focused(&refused), None, "a refusal is words and no control");
    }
}

#[test]
fn space_and_return_press_a_focused_button_and_the_host_is_asked_once() {
    for k in [rune::Key::Enter, rune::Key::Text(" ".into())] {
        let mut rt = window(Theme::Light, offline(with_frame(), 1));
        tab_to(&mut rt, keys::RETRY);
        key(&mut rt, k);
        assert_eq!(rt.state.sent, [Out::Retry]);
    }
}
