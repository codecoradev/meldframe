//! The toast: its clock, its words for the events of the real app layer, and what it draws. The message goes away by itself after the
//! `notice` duration of the tokens, takes the place of the one before it, and the button takes it away sooner.

mod common;

use common::live::*;
use common::*;
use feedback_ui_rune::{Out, ToastUi, Tone, keys, notice_for, notice_from_events};
use meldframe_app::{Action, Event, Frame};
use meldframe_ui_rune::bound::{self, Colour, Theme, colour, duration, duration_of};

fn up() -> u64 {
    duration_of(duration::NOTICE).as_millis() as u64
}

#[test]
fn a_message_stays_for_the_notice_duration_and_then_goes_by_itself() {
    let mut ui = ToastUi::default();
    assert_eq!(ui.current(), None);
    ui.show("Saved.", Tone::Warning, 1_000);
    assert_eq!(ui.current().map(|t| t.text.as_str()), Some("Saved."));
    assert!(!ui.tick(1_000 + up() - 1), "one millisecond short");
    assert!(ui.current().is_some());
    assert!(ui.tick(1_000 + up()), "its time is up");
    assert_eq!(ui.current(), None);
    assert!(!ui.tick(1_000 + 10 * up()), "nothing is left to take away");
}

#[test]
fn a_new_message_takes_the_place_of_the_old_and_starts_its_own_time() {
    let mut ui = ToastUi::default();
    ui.show("one", Tone::Warning, 0);
    ui.show("two", Tone::Danger, up() - 10);
    assert_eq!(
        ui.current().map(|t| (t.text.as_str(), t.tone)),
        Some(("two", Tone::Danger))
    );
    assert!(
        !ui.tick(up() + 10),
        "the first one's time does not take the second"
    );
    assert!(ui.tick(2 * up() - 10));
}

#[test]
fn the_same_words_said_twice_are_a_new_message() {
    let mut ui = ToastUi::default();
    ui.show("same", Tone::Warning, 0);
    let first = ui.current().map(|t| t.id);
    ui.show("same", Tone::Warning, 1);
    assert_ne!(first, ui.current().map(|t| t.id));
    assert!(ui.dismiss());
    assert!(!ui.dismiss(), "there is nothing to dismiss twice");
}

#[test]
fn the_region_is_always_on_the_page_and_the_message_is_put_into_it() {
    let mut rt = live(Theme::Dark, with_frame());
    let region = element(&rt, keys::TOAST_REGION).expect("the region is there with no message");
    assert_eq!(region.role, "status");
    assert!(element(&rt, &keys::toast(1)).is_none());
    update(&mut rt, |s| {
        s.toast
            .show("That node no longer exists.", Tone::Warning, s.now)
    });
    assert_eq!(
        text(&rt, "text").as_deref(),
        Some("That node no longer exists.")
    );
    let shown = element(&rt, &keys::toast(1)).expect("the message");
    assert_eq!(
        shown.fill.hex(),
        colour(Theme::Dark, Colour::WarningBg).hex()
    );
    // A second message with the same words is another element, which a screen reader reads again.
    update(&mut rt, |s| {
        s.toast
            .show("That node no longer exists.", Tone::Danger, s.now)
    });
    assert!(element(&rt, &keys::toast(1)).is_none());
    let again = element(&rt, &keys::toast(2)).expect("the second message");
    assert_eq!(
        again.fill.hex(),
        colour(Theme::Dark, Colour::DangerBg).hex()
    );
}

#[test]
fn the_dismiss_button_takes_the_message_away_at_once() {
    let mut rt = live(Theme::Light, with_frame());
    update(&mut rt, |s| {
        s.toast.show(
            "Too fast: wait a moment and try again.",
            Tone::Warning,
            s.now,
        )
    });
    press(&mut rt, keys::TOAST_CLOSE);
    assert_eq!(rt.state.sent, [Out::DismissToast]);
    assert_eq!(rt.state.toast.current(), None);
    assert!(element(&rt, &keys::toast(1)).is_none());
}

#[test]
fn a_refusal_of_the_app_layer_is_said_in_the_words_of_its_code() {
    let mut rt = live(Theme::Dark, with_frame());
    tell(
        &mut rt,
        Action::Move {
            id: "missing".into(),
            x: 1.0,
            y: 1.0,
        },
    );
    let code = rt
        .state
        .events
        .iter()
        .find_map(|e| match e {
            Event::Refused { code } => Some(code.clone()),
            _ => None,
        })
        .expect("the app refused it");
    let said = rt
        .state
        .toast
        .current()
        .expect("the toast says it")
        .text
        .clone();
    assert_eq!(
        Some(said.clone()),
        notice_for(&Event::Refused { code: code.clone() })
    );
    assert_eq!(said, "That node no longer exists.", "{code}");
}

#[test]
fn a_rejection_of_an_op_by_the_server_is_said_in_the_servers_words_and_a_refusal_for_good_is_not_a_retry()
 {
    let mut rt = live(Theme::Dark, with_frame());
    let key = sent_key(&mut rt);
    tell(
        &mut rt,
        Action::Frame {
            now_ms: 2,
            frame: Frame::Rejected {
                key,
                code: "conflict".into(),
                retryable: false,
            },
        },
    );
    assert_eq!(
        rt.state.toast.current().map(|t| t.text.as_str()),
        Some("Someone changed this node first. Look at its current state and try again.")
    );
}

#[test]
fn an_op_whose_retries_ran_out_is_said_too_because_the_view_went_back() {
    let mut rt = live(Theme::Dark, with_frame());
    let key = sent_key(&mut rt);
    let refuse = |now_ms| Action::Wire {
        wire: meldframe_app_model::Wire::OpRefused {
            now_ms,
            key: key.clone(),
            status: 502,
            body: "<html>bad gateway</html>".into(),
        },
    };
    let mut now = 100;
    for _ in 0..3 {
        tell(&mut rt, refuse(now));
        assert_eq!(
            rt.state.toast.current(),
            None,
            "a retry is under way: nothing to say yet"
        );
        now += 10_000;
        tell(&mut rt, Action::Tick { now_ms: now });
    }
    tell(&mut rt, refuse(now));
    assert_eq!(
        rt.state.toast.current().map(|t| t.text.as_str()),
        Some("The server could not be reached, so the change was not made. Try again in a moment.")
    );
}

#[test]
fn the_last_refusal_of_a_dispatch_wins_and_other_events_say_nothing() {
    let events = [
        Event::Refused {
            code: "not_found".into(),
        },
        Event::ToolChanged {
            tool: meldframe_app::Tool::Select,
        },
        Event::Refused {
            code: "limit".into(),
        },
        Event::PendingChanged { count: 0 },
    ];
    assert_eq!(
        notice_from_events(&events).as_deref(),
        Some("That is the most there can be.")
    );
    assert_eq!(notice_from_events(&events[1..2]), None);
    assert_eq!(notice_for(&Event::PendingChanged { count: 2 }), None);
    assert_eq!(
        notice_for(&Event::Refused {
            code: "weird_thing".into()
        })
        .as_deref(),
        Some("The change was not made (weird_thing).")
    );
}

#[test]
fn a_refusal_the_activity_panel_words_itself_is_not_said_twice() {
    let mut ui = ToastUi::default();
    let events = [Event::Refused {
        code: "forbidden".into(),
    }];
    assert!(!ui.saw(&events, true, 0), "covered by the panel");
    assert_eq!(ui.current(), None);
    assert!(ui.saw(&events, false, 0));
    assert_eq!(ui.current().map(|t| t.tone), Some(Tone::Warning));
    assert!(
        !ui.saw(&[Event::PendingChanged { count: 0 }], false, 1),
        "no refusal, no change"
    );
}

#[test]
fn what_is_said_of_an_image_that_could_not_be_loaded_names_its_code() {
    assert_eq!(
        feedback_ui_rune::image_problem("not_found"),
        "An image could not be loaded (not_found)."
    );
}

#[test]
fn the_toast_has_the_ink_of_its_tone_and_stands_at_the_bottom_of_the_tokens_tall_enough_for_its_button()
 {
    let rt = {
        let mut rt = live(Theme::Dark, with_frame());
        update(&mut rt, |s| s.toast.show("Hello", Tone::Warning, s.now));
        rt
    };
    let shown = element(&rt, &keys::toast(1)).expect("the message");
    let words = element(&rt, "text").expect("its words");
    assert_eq!(
        words.text_color.map(|c| c.hex()),
        Some(colour(Theme::Dark, Colour::Warning).hex())
    );
    let region = element(&rt, keys::TOAST_REGION).expect("the region");
    // Its bottom edge is the `bottom-24` of the web copy above the window's: 96 points.
    assert_eq!(
        region.rect[1] + region.rect[3],
        SIZE.1 - 4.0 * bound::space::S5
    );
    assert!(
        shown.rect[3] >= 24.0,
        "tall enough for the button: {:?}",
        shown.rect
    );
}

#[test]
fn the_host_can_ask_when_the_message_goes_and_a_clock_that_steps_back_does_not_keep_it_up() {
    let mut ui = ToastUi::default();
    assert_eq!(ui.expires_at(), None);
    ui.show("Saved.", Tone::Warning, 5_000);
    assert_eq!(ui.expires_at(), Some(5_000 + up()));
    ui.show("Again.", Tone::Warning, 4_000_000);
    assert_eq!(
        ui.expires_at(),
        Some(4_000_000 + up()),
        "a new message has its own time"
    );
    // The clock steps back an hour: the message is shown as of that time and is not kept for an hour and its duration.
    let back = 4_000_000 - 3_600_000;
    assert!(!ui.tick(back));
    assert_eq!(ui.expires_at(), Some(back + up()));
    assert!(
        ui.tick(back + up()),
        "gone when its duration has passed on the new clock"
    );
    assert_eq!(ui.expires_at(), None);
}

#[test]
fn a_long_message_with_no_space_in_it_wraps_inside_the_toast() {
    let mut rt = live(Theme::Dark, with_frame());
    update(&mut rt, |s| {
        s.toast.show("y".repeat(500), Tone::Danger, s.now)
    });
    let toast = rect(&rt, &keys::toast(1));
    let words = rt
        .elements()
        .into_iter()
        .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with("yyyy")))
        .expect("its words");
    let inside = |i: [f32; 4], o: [f32; 4]| {
        i[0] >= o[0] - 0.5 && i[0] + i[2] <= o[0] + o[2] + 0.5 && i[1] + i[3] <= o[1] + o[3] + 0.5
    };
    assert!(
        inside(words.rect, toast),
        "text {:?} toast {toast:?}",
        words.rect
    );
    assert!(inside(toast, [0.0, 0.0, SIZE.0, SIZE.1]), "toast {toast:?}");
    let mut one = live(Theme::Dark, with_frame());
    update(&mut one, |s| s.toast.show("short", Tone::Danger, s.now));
    let line = rect(&one, "notice-1")[3];
    assert!(
        toast[3] > 3.0 * line,
        "wrapped on several lines: {} against {line}",
        toast[3]
    );
}
