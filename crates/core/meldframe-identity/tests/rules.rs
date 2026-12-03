//! The pure rules: the ids and the actor, the subject, the display name, the sign-up decision and the first sign-in's rows.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_identity::{
    IdentityError, MAX_DISPLAY_NAME, MAX_ISSUER, MAX_SUBJECT, NewIds, PersonId, Role, SignIn,
    SignupPolicy, Subject, WorkspaceId, admit,
};
use meldframe_text::TextError;

const ISSUER: &str = "https://id.example/";

fn ids() -> NewIds {
    NewIds::from_entropy(&[7; 26])
}

fn claim(raw: &str) -> SignIn {
    let subject = Subject::new(ISSUER, "sub-1").unwrap();
    SignIn::new(subject, raw, ids(), SignupPolicy::Allowlist)
}

#[test]
fn a_subject_keeps_its_two_parts_and_bounds_each_of_them() {
    let s = Subject::new(ISSUER, "sub-1").unwrap();
    assert_eq!((s.issuer(), s.subject()), (ISSUER, "sub-1"));
    assert_ne!(s, Subject::new("https://other.example/", "sub-1").unwrap());
    assert!(Subject::new(ISSUER, &"s".repeat(MAX_SUBJECT)).is_ok());
    assert_eq!(
        Subject::new(ISSUER, &"s".repeat(MAX_SUBJECT + 1)),
        Err(IdentityError::BadSubject(TextError::TooManyBytes(
            MAX_SUBJECT
        )))
    );
    assert_eq!(
        Subject::new(&"i".repeat(MAX_ISSUER + 1), "x"),
        Err(IdentityError::BadIssuer(TextError::TooManyBytes(
            MAX_ISSUER
        )))
    );
    assert_eq!(
        Subject::new("", "x"),
        Err(IdentityError::BadIssuer(TextError::Empty))
    );
    assert_eq!(
        Subject::new(ISSUER, ""),
        Err(IdentityError::BadSubject(TextError::Empty))
    );
    assert!(matches!(
        Subject::new(ISSUER, "a\u{202e}b"),
        Err(IdentityError::BadSubject(TextError::Hidden('\u{202e}')))
    ));
}

#[test]
fn a_display_name_is_cleaned_capped_and_never_empty() {
    assert_eq!(
        claim("Ada Lovelace").into_rows().0.display_name,
        "Ada Lovelace"
    );
    // Bidirectional and zero-width characters go, white space folds, the ends are trimmed.
    assert_eq!(
        claim("  Ada\u{202e} \u{200b}\tLovelace ")
            .into_rows()
            .0
            .display_name,
        "Ada Lovelace"
    );
    let long = "x".repeat(300);
    let name = claim(&long).into_rows().0.display_name;
    assert_eq!(name.chars().count(), MAX_DISPLAY_NAME);
    // Nothing left to show: the word Person and four characters of the id.
    let fallback = format!("Person {}", &ids().person.as_str()[4..8]);
    for empty in ["", "   ", "\u{200b}\u{202e}"] {
        assert_eq!(claim(empty).into_rows().0.display_name, fallback);
    }
}

#[test]
fn a_first_sign_in_is_one_person_one_personal_workspace_and_one_owner_membership() {
    let (person, workspace, membership) = claim("Ada").into_rows();
    assert_eq!(person.id, ids().person);
    assert_eq!(
        (person.subject.issuer(), person.subject.subject()),
        (ISSUER, "sub-1")
    );
    assert!(!person.is_disabled());
    assert_eq!(workspace.id, ids().workspace);
    assert_eq!(workspace.owner, person.id);
    assert!(meldframe_text::workspace_name(&workspace.name).is_ok());
    assert_eq!(membership.workspace, workspace.id);
    assert_eq!(membership.person, person.id);
    assert_eq!(membership.role, Role::Owner);
}

#[test]
fn the_signup_decision_is_the_allow_list_by_default_and_a_cap_when_open() {
    use SignupPolicy::{Allowlist, Open};
    assert_eq!(admit(Allowlist, true, 1_000), Ok(()));
    assert_eq!(admit(Allowlist, false, 0), Err(IdentityError::SignupClosed));
    assert_eq!(admit(Open { max_people: 2 }, false, 1), Ok(()));
    assert_eq!(
        admit(Open { max_people: 2 }, true, 2),
        Err(IdentityError::PeopleFull)
    );
    assert_eq!(
        admit(Open { max_people: 0 }, false, 0),
        Err(IdentityError::PeopleFull)
    );
}

const BYTES: [u8; 26] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 255, 254, 253, 252, 251, 250, 249, 248, 247, 246,
    245, 244, 243,
];

#[test]
fn an_id_is_its_prefix_and_twenty_base32_characters() {
    let ids = NewIds::from_entropy(&BYTES);
    let (p, w) = (ids.person.as_str(), ids.workspace.as_str());
    assert!(p.starts_with("per_") && p.len() == 24, "{p}");
    assert!(w.starts_with("ws_") && w.len() == 23, "{w}");
    for body in [&p[4..], &w[3..]] {
        assert!(body.bytes().all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7')));
    }
}

#[test]
fn the_same_bytes_make_the_same_ids_and_other_bytes_other_ids() {
    let a = NewIds::from_entropy(&BYTES);
    assert_eq!(a, NewIds::from_entropy(&BYTES));
    let mut other = BYTES;
    other[0] ^= 0x80;
    assert_ne!(a.person, NewIds::from_entropy(&other).person);
    // The last byte of each half reaches the id: all 100 bits of a half count (byte 12 gives its top four).
    let mut last = BYTES;
    last[12] ^= 0x80;
    assert_ne!(a.person, NewIds::from_entropy(&last).person);
}

#[test]
fn known_entropy_gives_known_ids() {
    let zero = NewIds::from_entropy(&[0x00; 26]);
    assert_eq!(zero.person.as_str(), format!("per_{}", "a".repeat(20)));
    assert_eq!(zero.workspace.as_str(), format!("ws_{}", "a".repeat(20)));
    let full = NewIds::from_entropy(&[0xFF; 26]);
    assert_eq!(full.person.as_str(), format!("per_{}", "7".repeat(20)));
}

#[test]
fn an_id_parses_back_and_a_wrong_shape_is_refused() {
    let ids = NewIds::from_entropy(&BYTES);
    assert_eq!(PersonId::parse(ids.person.as_str()), Ok(ids.person.clone()));
    assert_eq!(
        WorkspaceId::parse(ids.workspace.as_str()),
        Ok(ids.workspace)
    );
    for bad in [
        "",
        "per_",
        "per_abcdefghijklmnopqrs",
        "per_abcdefghijklmnopqrstu",
        "per_ABCDEFGHIJKLMNOPQRST",
        "per_abcdefghijklmnopqr01",
        "per_abcdefghijklmnopqrs\u{200b}",
        "ws_abcdefghijklmnopqrst",
        "agent:per_abcdefghijklmnopqrst",
    ] {
        assert!(PersonId::parse(bad).is_err(), "{bad:?}");
    }
    assert!(WorkspaceId::parse("per_abcdefghijklmnopqrst").is_err());
}

#[test]
fn the_actor_of_a_person_is_person_colon_id_and_reads_back() {
    let id = NewIds::from_entropy(&BYTES).person;
    let actor = id.actor();
    assert_eq!(actor, format!("person:{}", id.as_str()));
    assert_eq!(PersonId::from_actor(&actor), Some(id));
    // An agent actor, an actor with no id and a loose spelling are nobody.
    assert_eq!(PersonId::from_actor("agent:gr_abcdefghijklmnopqrst"), None);
    assert_eq!(PersonId::from_actor("person:"), None);
    assert_eq!(PersonId::from_actor("person:alice@example.com"), None);
}

#[test]
fn the_actor_is_a_valid_actor_string_and_names_a_person_to_the_lanes() {
    let actor = NewIds::from_entropy(&BYTES).person.actor();
    assert!(meldframe_text::actor(&actor).is_ok());
    assert!(!meldframe_text::is_agent(&actor));
}
