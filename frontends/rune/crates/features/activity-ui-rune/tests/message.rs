//! The status line of the panel and Create checkpoint: the words of a refusal, a revert and a restore (and that every code the app layer
//! refuses with has some), what the last request was about, the line on the screen, and the button.

mod common;

use activity_ui_rune::{About, Message, PanelUi, Tone, message_for, refusal_words};
use common::*;
use meldframe_app_model::{Action, ActivityOp, CheckpointsStatus, Event, RevertSkip};
use meldframe_ui_rune::bound::{Colour, Theme, colour};

fn refused(code: &str) -> Event {
    Event::Refused {
        code: code.to_owned(),
    }
}

/// The codes the app layer refuses with, read from its sources (a copy here would drift): the review, the activity and the checkpoint
/// code of `meldframe-app`, the plans of a revert and a restore, and the feed. The scan looks at the text with its spaces taken out.
fn app_codes() -> Vec<String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../../crates");
    let read =
        |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
    let mut found = std::collections::BTreeSet::new();
    let mut scan = |src: String, opens: &[&str]| {
        let flat: String = src.split_whitespace().collect();
        for open in opens {
            for (at, _) in flat.match_indices(open) {
                let rest = &flat[at + open.len()..];
                if let Some(end) = rest.find('"') {
                    let code = &rest[..end];
                    if !code.is_empty() && code.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                    {
                        found.insert(code.to_owned());
                    }
                }
            }
        }
    };
    for f in [
        "app/meldframe-app/src/app/review.rs",
        "app/meldframe-app/src/app/activity.rs",
        "app/meldframe-app/src/app/checkpoints.rs",
    ] {
        scan(read(f), &["refuse(&mutself.events,\"", "self.say(\""]);
    }
    scan(read("app/meldframe-app/src/review/record.rs"), &["Err(\""]);
    scan(read("core/meldframe-activity/src/feed.rs"), &["ok_or(\""]);
    found.into_iter().collect()
}

/// The words of `GLOSSARY.md`'s `_Avoid_` lines that could come up in this panel's text: Workspace (team, organization, account), File
/// (document), Actor (user, author), Lane and Run (session), Review (approval), Revert (rollback), Checkpoint (snapshot), Op (operation)
/// and Mutation. Not here: `undo`, which the panel says of one's own batch (`One undo takes them back.`, as the glossary allows), and
/// `request`, which the words for `key_reused` use for the server's request and not for an Op.
const AVOIDED: [&str; 12] = [
    "account",
    "team",
    "organization",
    "document",
    "user",
    "author",
    "session",
    "approval",
    "rollback",
    "snapshot",
    "operation",
    "mutation",
];

/// Whether `words` holds `avoided`, or its plural, as a whole word (`steam` does not hold `team`).
fn holds(words: &str, avoided: &str) -> bool {
    words
        .to_lowercase()
        .split(|c: char| !c.is_alphabetic())
        .any(|w| w == avoided || w.strip_suffix('s') == Some(avoided))
}

#[test]
fn no_word_of_a_refusal_or_of_why_create_is_off_is_one_that_the_glossary_avoids() {
    use activity_ui_rune::{create_why_not, refusal_codes};
    // The web copy still says "This account may not make checkpoints" (until E8.6); this panel says "You".
    let mut all: Vec<&str> = Vec::new();
    // Every code of both tables, read from them and not from the app layer's sources (a code only the server sends is in no source of
    // the app layer), each in the words of both kinds of request.
    for code in refusal_codes() {
        for about in [About::Other, About::Checkpoint] {
            all.extend(refusal_words(code, about));
        }
    }
    // And the codes the app layer's sources name.
    for code in app_codes() {
        for about in [About::Other, About::Checkpoint] {
            all.extend(refusal_words(&code, about));
        }
    }
    let said: Vec<String> = [
        Event::Reverted {
            requested: 4,
            skipped: vec![
                RevertSkip {
                    node: "n".into(),
                    what: "x".into(),
                    reason: meldframe_app_model::RevertSkipReason::ChangedSince,
                };
                2
            ],
        },
        Event::Restored {
            id: "cp".into(),
            requested: 4,
        },
    ]
    .iter()
    .filter_map(|e| message_for(std::slice::from_ref(e), About::Other))
    .map(|m| m.text)
    .collect();
    all.extend(said.iter().map(String::as_str));
    for status in [
        CheckpointsStatus::Unread,
        CheckpointsStatus::Absent,
        CheckpointsStatus::Loaded,
    ] {
        all.extend(create_why_not(false, status));
    }
    assert!(all.len() > 30, "the scan found the words: {}", all.len());
    for words in all {
        for avoided in AVOIDED {
            assert!(!holds(words, avoided), "{avoided} in {words:?}");
        }
    }
}

#[test]
fn the_check_for_avoided_words_sees_a_whole_word_and_not_a_part_of_one() {
    assert!(holds("Too fast: ask your team to wait.", "team"));
    assert!(holds(
        "Your organization lost that checkpoint.",
        "organization"
    ));
    assert!(holds("Two Teams may not.", "team"));
    assert!(holds("Ask the team-mate.", "team"), "a hyphen ends a word");
    assert!(!holds("Steam is not it.", "team"));
    assert!(!holds("Accounting is not it.", "account"));
}

#[test]
fn the_codes_are_read_from_the_sources_and_include_the_ones_the_review_flows_refuse_with() {
    let codes = app_codes();
    for want in [
        "batch_incomplete",
        "checkpoint_failed",
        "checkpoint_pending",
        "log_mismatch",
        "no_batch_number",
        "nothing_to_restore",
        "nothing_to_revert",
        "unknown_batch",
        "unknown_checkpoint",
    ] {
        assert!(
            codes.iter().any(|c| c == want),
            "{want} is not among {codes:?}"
        );
    }
}

#[test]
fn every_code_the_app_layer_refuses_with_has_words_and_the_words_are_never_the_code() {
    let mut codes = app_codes();
    codes.extend(
        [
            "forbidden",
            "not_found",
            "invalid",
            "rate_limited",
            "unavailable",
        ]
        .map(String::from),
    );
    for code in codes {
        let said = message_for(&[refused(&code)], About::Other)
            .unwrap_or_else(|| panic!("no words for {code}"));
        assert_eq!(said.tone, Tone::Warning);
        assert!(
            !said.text.contains(&code) && !said.text.contains('_'),
            "{code}: {}",
            said.text
        );
    }
}

#[test]
fn a_code_with_no_words_is_left_to_the_toast_and_does_not_hide_a_later_event() {
    assert_eq!(message_for(&[refused("odd_code")], About::Other), None);
    assert_eq!(refusal_words("constructor", About::Other), None);
    let revert = Event::Reverted {
        requested: 1,
        skipped: vec![],
    };
    assert!(
        message_for(&[refused("odd_code"), revert], About::Other)
            .unwrap()
            .text
            .starts_with("Reverted")
    );
}

#[test]
fn a_revert_and_a_restore_say_what_they_sent_and_what_they_left() {
    let say = |e: Event| message_for(&[e], About::Other).unwrap();
    assert_eq!(
        say(Event::Reverted {
            requested: 4,
            skipped: vec![]
        }),
        Message {
            tone: Tone::Info,
            text: "Reverted: 4 changes sent. One undo takes them back.".into()
        }
    );
    let skipped = vec![
        RevertSkip {
            node: "n".into(),
            what: "x".into(),
            reason: meldframe_app_model::RevertSkipReason::ChangedSince
        };
        2
    ];
    assert_eq!(
        say(Event::Reverted {
            requested: 1,
            skipped
        })
        .text,
        "Reverted: 1 change sent, 2 parts left as they are. One undo takes them back."
    );
    assert_eq!(
        say(Event::Restored {
            id: "cp".into(),
            requested: 3
        })
        .text,
        "Restored: 3 changes sent. One undo takes them back."
    );
}

#[test]
fn a_refusal_is_worded_for_a_checkpoint_when_the_last_request_was_one() {
    let said = |code: &str, about| message_for(&[refused(code)], about).unwrap().text;
    assert_eq!(
        said("forbidden", About::Other),
        "You may not accept or flag batches in this file."
    );
    assert_eq!(
        said("forbidden", About::Checkpoint),
        "You may not make or restore checkpoints in this file."
    );
    assert!(said("invalid", About::Checkpoint).starts_with("That label cannot be used"));
    // A code a checkpoint request has no words of its own for falls back to the review's.
    assert_eq!(
        said("rate_limited", About::Checkpoint),
        said("rate_limited", About::Other)
    );
}

#[test]
fn the_panel_remembers_what_the_last_request_was_about() {
    let batch = meldframe_app_model::BatchRef {
        actor: "agent:a".into(),
        key_prefix: "p".into(),
    };
    let mut ui = PanelUi::default();
    let forbidden = [refused("forbidden")];
    assert!(ui.saw(&forbidden));
    assert!(
        ui.message
            .as_ref()
            .unwrap()
            .text
            .starts_with("You may not accept")
    );
    assert!(!ui.saw(&forbidden), "the same line again changes nothing");
    ui.sent(&Action::CreateCheckpoint {
        label: String::new(),
    });
    assert!(ui.saw(&forbidden));
    assert!(
        ui.message
            .as_ref()
            .unwrap()
            .text
            .starts_with("You may not make"),
        "a checkpoint request"
    );
    ui.sent(&Action::SetBatchReview {
        batch: batch.clone(),
        state: meldframe_app_model::ReviewState::Accepted,
    });
    ui.message = None;
    ui.saw(&forbidden);
    assert!(
        ui.message
            .as_ref()
            .unwrap()
            .text
            .starts_with("You may not accept"),
        "a review goes back to the review's words"
    );
    ui.sent(&Action::Activity {
        op: ActivityOp::ConfirmRevert { batch },
    });
    ui.message = None;
    ui.saw(&forbidden);
    assert!(
        ui.message
            .as_ref()
            .unwrap()
            .text
            .starts_with("You may not make"),
        "a confirmed revert makes a checkpoint first"
    );
}

#[test]
fn a_checkpoint_that_was_made_is_said_and_nothing_else_is_said_for_a_dispatch_with_no_news() {
    let mut ui = PanelUi::default();
    assert!(!ui.saw(&[]));
    assert!(ui.saw(&[Event::CheckpointMade { key: "k".into() }]));
    assert_eq!(
        ui.message,
        Some(Message {
            tone: Tone::Info,
            text: "Checkpoint made.".into()
        })
    );
}

#[test]
fn the_line_is_in_a_status_region_that_is_always_there_and_its_fill_follows_the_tone() {
    let mut rt = window(Theme::Dark, fixtures::busy());
    assert_eq!(element(&rt, "activity-message").unwrap().role, "status");
    assert!(element(&rt, "message-line").is_none(), "nothing is said");
    update(&mut rt, |s| {
        s.ui.saw(&[refused("forbidden")]);
    });
    assert_eq!(
        text(&rt, "message-text").as_deref(),
        Some("You may not accept or flag batches in this file.")
    );
    assert_eq!(
        element(&rt, "message-line").unwrap().fill.hex(),
        colour(Theme::Dark, Colour::WarningBg).hex()
    );
    update(&mut rt, |s| {
        s.ui.message = None;
        s.ui.saw(&[Event::Restored {
            id: "c".into(),
            requested: 1,
        }]);
    });
    assert_eq!(
        element(&rt, "message-line").unwrap().fill.hex(),
        colour(Theme::Dark, Colour::Field).hex()
    );
    // The region is the same element with or without the line: a live region that appears with its text is not announced.
    assert!(element(&rt, "activity-message").is_some());
}

#[test]
fn create_checkpoint_is_a_button_where_the_caller_may_make_one_and_says_why_not_where_it_may_not() {
    let mut rt = window(Theme::Dark, fixtures::busy());
    press(&mut rt, "checkpoint-create");
    assert_eq!(rt.state.sent, ["Action(CreateCheckpoint { label: \"\" })"]);
    assert!(element(&rt, "checkpoint-create-why").is_none());
    let disabled = |rt: &Rt| {
        let tree = rt.accessibility_tree();
        let (_, n) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.author_id() == Some("checkpoint-create"))
            .unwrap();
        n.is_disabled()
    };
    assert!(!disabled(&rt));
    for (status, words) in [
        (
            CheckpointsStatus::Unread,
            "The checkpoints have not loaded yet.",
        ),
        (
            CheckpointsStatus::Absent,
            "This server does not keep checkpoints.",
        ),
        (
            CheckpointsStatus::Loaded,
            "You may not make checkpoints in this file.",
        ),
    ] {
        update(&mut rt, |s| {
            s.can_create = false;
            s.status = status;
        });
        assert!(disabled(&rt), "{status:?}");
        assert_eq!(text(&rt, "checkpoint-create-why").as_deref(), Some(words));
    }
}
