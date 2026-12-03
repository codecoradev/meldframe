//! The banners over the canvas, from the connection states the real app layer makes: which banner each state has, its words, its button,
//! and the two live regions it is put into. Nothing is decided here that the app layer did not say.

mod common;

use common::live::*;
use common::*;
use feedback_ui_rune::{BannerAction, Out, Tone, banners, canvas_banner, connection_banner, keys};
use meldframe_app::Action;
use meldframe_ui_rune::bound::Theme;
use rune::Pick;

#[test]
fn a_connection_that_is_connecting_or_live_has_no_banner() {
    let connecting = meldframe_app::App::new(OWN, "test", 1, with_frame(), 0).expect("loads");
    assert_eq!(connection_banner(connecting.state()), None);
    assert_eq!(connection_banner(app_over(with_frame()).state()), None);
}

#[test]
fn reconnecting_says_the_attempt_and_how_many_changes_wait() {
    let one = connection_banner(reconnecting(with_frame(), 0).state()).expect("a banner");
    assert_eq!(one.text, "Reconnecting to the server. Attempt 1.");
    assert_eq!(
        (one.id, one.tone, one.action),
        ("connection", Tone::Warning, None)
    );
    let some = connection_banner(reconnecting(with_frame(), 2).state()).expect("a banner");
    assert_eq!(
        some.text,
        "Reconnecting to the server. 2 changes will be sent when it is back; keep this window open. Attempt 1."
    );
}

#[test]
fn offline_offers_retry_and_counts_changes_in_the_singular_and_the_plural() {
    let state = |n| connection_banner(offline(with_frame(), n).state()).expect("a banner");
    assert_eq!(state(0).text, "Offline. Can't reach the server.");
    assert_eq!(
        state(1).text,
        "Offline. Can't reach the server. 1 change is waiting to be sent; keep this window open."
    );
    assert_eq!(
        state(3).text,
        "Offline. Can't reach the server. 3 changes are waiting to be sent; keep this window open."
    );
    assert_eq!(state(1).action, Some(BannerAction::Retry));
}

#[test]
fn a_halt_without_a_refusal_says_the_two_no_longer_agree_and_offers_reload() {
    let b = connection_banner(diverged(with_frame()).state()).expect("a banner");
    assert_eq!(
        b.text,
        "This window and the server no longer agree about the file."
    );
    assert_eq!(
        (b.id, b.tone, b.action),
        ("halted", Tone::Danger, Some(BannerAction::Reload))
    );
}

#[test]
fn a_refused_client_says_why_from_the_code_and_the_servers_message_and_has_no_button() {
    let kind = refused(
        with_frame(),
        "client_kind_refused",
        "this server does not accept desktop clients; it accepts: web, agent",
    );
    let b = connection_banner(kind.state()).expect("a banner");
    assert_eq!(
        b.text,
        "The server does not accept this kind of client. Edits are not sent. The server said: this server does not accept desktop clients; it accepts: web, agent"
    );
    assert_eq!((b.id, b.tone, b.action), ("refused", Tone::Danger, None));
    // A message the server did not send leaves the words of the code alone, and a build that is too old is told to update.
    let old = refused(with_frame(), "client_too_old", "");
    let b = connection_banner(old.state()).expect("a banner");
    assert_eq!(
        b.text,
        "This app is older than the server accepts. Update it. Edits are not sent."
    );
}

#[test]
fn the_canvas_that_could_not_start_comes_first_and_says_what_the_platform_said() {
    assert_eq!(canvas_banner("").text, "The canvas could not start.");
    assert_eq!(
        canvas_banner("no adapter").text,
        "The canvas could not start: no adapter"
    );
    let list = banners(offline(with_frame(), 0).state(), Some(""));
    let ids: Vec<_> = list.iter().map(|b| b.id).collect();
    assert_eq!(ids, ["canvas-error", "connection"]);
    assert_eq!(banners(app_over(with_frame()).state(), None), []);
}

#[test]
fn the_dangers_are_in_the_alert_region_and_the_warnings_in_the_status_region() {
    let mut rt = window(Theme::Dark, offline(with_frame(), 1));
    update(&mut rt, |s| s.canvas_error = Some(String::new()));
    let parent_of = |rt: &LiveRt, key: &str| {
        let all = rt.elements();
        let at = all
            .iter()
            .find(|e| e.key.as_deref() == Some(key))
            .and_then(|e| e.parent);
        at.and_then(|p| all[p].key.clone())
    };
    assert_eq!(
        parent_of(&rt, "banner-canvas-error").as_deref(),
        Some(keys::ALERTS)
    );
    assert_eq!(
        parent_of(&rt, "banner-connection").as_deref(),
        Some(keys::STATUSES)
    );
    assert_eq!(node(&rt, keys::ALERTS)["role"], "alert");
    assert_eq!(node(&rt, keys::STATUSES)["role"], "status");
}

#[test]
fn retry_and_reload_are_requests_for_the_host_and_a_refusal_has_no_button() {
    let mut rt = window(Theme::Dark, offline(with_frame(), 1));
    press(&mut rt, keys::RETRY);
    assert_eq!(rt.state.sent, [Out::Retry]);
    let mut rt = window(Theme::Dark, diverged(with_frame()));
    press(&mut rt, keys::RELOAD);
    assert_eq!(rt.state.sent, [Out::Reload]);
    let rt = window(Theme::Dark, refused(with_frame(), "client_too_old", ""));
    assert!(element(&rt, "banner-refused").is_some());
    assert!(
        !rt.elements().iter().any(|e| e.role == "button"),
        "nothing mends a refusal by trying again"
    );
}

#[test]
fn a_banner_follows_the_connection_as_the_app_layer_moves_it() {
    let mut rt = live(Theme::Dark, with_frame());
    assert!(element(&rt, "banner-connection").is_none());
    tell(&mut rt, Action::Disconnected {});
    assert_eq!(
        text(&rt, "text").as_deref(),
        Some("Offline. Can't reach the server.")
    );
    tell(&mut rt, Action::Reconnect { now_ms: 5_000 });
    assert_eq!(
        text(&rt, "text").as_deref(),
        Some("Reconnecting to the server. Attempt 1.")
    );
    assert!(
        element(&rt, keys::RETRY).is_none(),
        "no button while an attempt is under way"
    );
    tell(&mut rt, Action::Connected { now_ms: 6_000 });
    assert!(
        element(&rt, "banner-connection").is_none(),
        "live again: nothing to say"
    );
}

#[test]
fn the_stack_takes_no_pointer_but_for_a_button() {
    let rt = window(Theme::Light, offline(with_frame(), 2));
    let pick = Pick::new().interactive(true);
    for (x, y) in [
        (2.0, 2.0),
        (640.0, 6.0),
        (1270.0, 60.0),
        (640.0, 400.0),
        (20.0, 790.0),
    ] {
        assert!(
            rt.element_at_with(x, y, pick).is_none(),
            "something takes the pointer at {x},{y}"
        );
    }
    let [x, y, w, h] = rect(&rt, keys::RETRY);
    let hit = rt
        .element_at_with(x + w / 2.0, y + h / 2.0, pick)
        .expect("the button");
    assert!(
        hit.key()
            .is_some_and(|k| k.starts_with(keys::RETRY) || k == "label"),
        "{:?}",
        hit.key()
    );
}

/// `inner` lies inside `outer`, to half a point.
fn inside(inner: [f32; 4], outer: [f32; 4]) -> bool {
    inner[0] >= outer[0] - 0.5
        && inner[1] >= outer[1] - 0.5
        && inner[0] + inner[2] <= outer[0] + outer[2] + 0.5
        && inner[1] + inner[3] <= outer[1] + outer[3] + 0.5
}

#[test]
fn a_long_text_with_no_space_in_it_stays_inside_its_banner_and_the_window() {
    let long = "x".repeat(500);
    // A box that holds the text on one line reports one line high and lets the glyphs run past its edge, so the lines are counted too.
    let mut quiet = live(Theme::Dark, with_frame());
    update(&mut quiet, |s| s.canvas_error = Some("short".into()));
    let short = quiet
        .elements()
        .into_iter()
        .find(|e| e.text.as_deref().is_some_and(|t| t.ends_with("short")))
        .expect("the short text")
        .rect[3];
    let mut canvas = live(Theme::Dark, with_frame());
    update(&mut canvas, |s| s.canvas_error = Some(long.clone()));
    let refusal = window(
        Theme::Dark,
        refused(with_frame(), "client_kind_refused", &long),
    );
    for (name, rt, id) in [
        ("canvas error", canvas, "banner-canvas-error"),
        ("refused client", refusal, "banner-refused"),
    ] {
        let banner = rect(&rt, id);
        let text = rt
            .elements()
            .into_iter()
            .find(|e| e.text.as_deref().is_some_and(|t| t.contains("xxxx")))
            .unwrap_or_else(|| panic!("{name}: no text"));
        assert!(
            inside(text.rect, banner),
            "{name}: text {:?} banner {banner:?}",
            text.rect
        );
        assert!(
            inside(banner, [0.0, 0.0, SIZE.0, SIZE.1]),
            "{name}: banner {banner:?}"
        );
        assert!(
            text.rect[3] > 3.0 * short,
            "{name}: one line {short}, text {:?}",
            text.rect
        );
    }
}
