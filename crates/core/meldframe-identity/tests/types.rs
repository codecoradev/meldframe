//! The values of sessions and grants: names made by hashing, secrets, ids, client ids, caps and labels, with hostile
//! input and the words a store writes (ADR-0022). The values of a login attempt are in `attempt_values.rs`.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_identity::{
    AttemptName, AttemptSecret, ClientHash, ClientId, DIGEST_LEN, EndReason, GrantId, GrantState,
    IdentityError, IdpRevoke, LABEL_FALLBACK, MAX_CLIENT_ID, MAX_LABEL, MAX_SID, NewSession,
    PersonId, RevokeReason, SECRET_ENTROPY, SessionName, SessionSecret, TierCap, WeakEntropy,
    WorkspaceId, grant_label, is_digest, sha256_hex,
};
use meldframe_module::RiskTier;

fn drawn(n: u8) -> [u8; SECRET_ENTROPY] {
    let mut bytes = [0x6Bu8; SECRET_ENTROPY];
    bytes[0] = n;
    bytes[31] = n.wrapping_add(1);
    bytes
}

#[test]
fn sha256_of_known_text_is_the_known_digest() {
    assert_eq!(
        sha256_hex(""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex("abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(sha256_hex("abc").len(), DIGEST_LEN);
    // One byte of difference is a different digest, and a multi-byte character is hashed as its bytes.
    assert_ne!(sha256_hex("abc"), sha256_hex("abd"));
    assert_eq!(sha256_hex("é"), sha256_hex("\u{e9}"));
    assert_ne!(sha256_hex("e"), sha256_hex("é"));
}

#[test]
fn a_digest_has_exactly_sixty_four_lower_case_hex_digits() {
    let good = sha256_hex("x");
    assert!(is_digest(&good));
    assert!(!is_digest(""));
    assert!(!is_digest(&good[..63]));
    assert!(!is_digest(&format!("{good}0")));
    assert!(!is_digest(&good.to_uppercase()));
    assert!(!is_digest(&format!("g{}", &good[1..])));
    assert!(!is_digest(&format!(" {}", &good[1..])));
    assert!(!is_digest(&format!("{}\u{e9}", &good[..62])));
    assert!(!is_digest(&"0".repeat(65)));
    assert!(is_digest(&"0".repeat(64)));
}

#[test]
fn a_name_is_the_digest_of_its_text_parses_back_and_refuses_any_other_shape() {
    let name = SessionName::of("cookie");
    assert_eq!(name.as_str(), sha256_hex("cookie"));
    assert_eq!(SessionName::parse(name.as_str()), Ok(name.clone()));
    for bad in [
        "",
        "cookie",
        &name.as_str().to_uppercase(),
        &name.as_str()[1..],
    ] {
        assert!(SessionName::parse(bad).is_err(), "{bad:?}");
        assert!(AttemptName::parse(bad).is_err());
        assert!(ClientHash::parse(bad).is_err());
    }
    // The name of an attempt and of a session are different types of the same digest.
    assert_eq!(AttemptName::of("cookie").as_str(), name.as_str());
}

#[test]
fn a_name_never_shows_in_debug_but_a_client_hash_may() {
    let session = SessionName::of("cookie");
    let attempt = AttemptName::of("cookie");
    let hash = ClientId::new("client-a").unwrap().hash();
    assert_eq!(format!("{session:?}"), "SessionName(<redacted>)");
    assert_eq!(format!("{attempt:?}"), "AttemptName(<redacted>)");
    assert!(!format!("{session:?}{attempt:?}").contains(&sha256_hex("cookie")));
    assert!(format!("{hash:?}").contains(&sha256_hex("client-a")));
}

#[test]
fn a_cookie_value_is_forty_three_url_safe_characters_of_the_bytes_drawn() {
    let secret = SessionSecret::from_entropy(&drawn(1)).unwrap();
    let cookie = secret.cookie();
    assert_eq!(cookie.len(), 43);
    assert!(
        cookie
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    );
    assert_eq!(
        cookie,
        SessionSecret::from_entropy(&drawn(1)).unwrap().cookie()
    );
    assert_ne!(
        cookie,
        SessionSecret::from_entropy(&drawn(2)).unwrap().cookie()
    );
    assert_eq!(secret.name(), SessionName::of(cookie));
    // The name does not hold the cookie, and Debug shows neither.
    assert!(!secret.name().as_str().contains(cookie));
    assert_eq!(format!("{secret:?}"), "SessionSecret(<redacted>)");
    let attempt = AttemptSecret::from_entropy(&drawn(1)).unwrap();
    assert_eq!(attempt.cookie(), cookie);
    assert_eq!(attempt.name(), AttemptName::of(cookie));
    assert_eq!(format!("{attempt:?}"), "AttemptSecret(<redacted>)");
}

#[test]
fn entropy_that_is_one_byte_repeated_makes_no_secret() {
    for byte in [0u8, 1, 0x55, 0xFF] {
        let weak = [byte; SECRET_ENTROPY];
        assert_eq!(SessionSecret::from_entropy(&weak).err(), Some(WeakEntropy));
        assert_eq!(AttemptSecret::from_entropy(&weak).err(), Some(WeakEntropy));
    }
    // One byte different anywhere is enough for the check, which is not a test of randomness.
    for at in [0, 15, 31] {
        let mut almost = [7u8; SECRET_ENTROPY];
        almost[at] = 8;
        assert!(SessionSecret::from_entropy(&almost).is_ok());
    }
    assert_eq!(WeakEntropy.to_string(), "the entropy is one byte repeated");
}

#[test]
fn a_session_id_of_the_provider_is_an_identifier_refused_and_never_cleaned() {
    let make = |sid: Option<&str>| {
        NewSession::new(
            SessionName::of("n"),
            PersonId::from_entropy(&[1; 13]),
            WorkspaceId::from_entropy(&[1; 13]),
            sid,
        )
    };
    assert_eq!(make(None).unwrap().idp_sid(), None);
    assert_eq!(make(Some("sid-1")).unwrap().idp_sid(), Some("sid-1"));
    assert!(make(Some(&"s".repeat(MAX_SID))).is_ok());
    for bad in [
        "",
        &"s".repeat(MAX_SID + 1),
        "sid\u{202e}1",
        "sid\u{200b}",
        "sid\n1",
        "sid\u{0}",
        "\u{feff}sid",
    ] {
        assert!(
            matches!(make(Some(bad)), Err(IdentityError::BadSessionId(_))),
            "{bad:?}"
        );
    }
}

#[test]
fn a_grant_id_is_gr_and_twenty_base32_characters_with_an_agent_actor() {
    let id = GrantId::from_entropy(&[7; 13]);
    assert!(id.as_str().starts_with("gr_") && id.as_str().len() == 23);
    assert_eq!(id.actor(), format!("agent:{}", id.as_str()));
    assert_eq!(GrantId::from_actor(&id.actor()), Some(id.clone()));
    assert_eq!(GrantId::parse(id.as_str()), Ok(id.clone()));
    for bad in [
        "",
        "gr_",
        "per_aaaaaaaaaaaaaaaaaaaa",
        "gr_AAAAAAAAAAAAAAAAAAAA",
        "gr_aaaaaaaaaaaaaaaaaaaaa",
        "gr_aaaaaaaaaaaaaaaaaaa",
        "gr_aaaaaaaaaaaaaaaaaaa1",
    ] {
        assert!(GrantId::parse(bad).is_err(), "{bad:?}");
    }
    for actor in [
        id.as_str(),
        &format!("person:{}", id.as_str()),
        &format!("agent:{}x", id.as_str()),
        &format!("agent: {}", id.as_str()),
        "agent:",
    ] {
        assert_eq!(GrantId::from_actor(actor), None, "{actor:?}");
    }
    // A person's actor is not a grant's, and the other way round.
    assert_eq!(PersonId::from_actor(&id.actor()), None);
}

#[test]
fn a_client_id_is_visible_ascii_of_one_to_two_thousand_and_forty_eight_bytes() {
    assert_eq!(MAX_CLIENT_ID, 2_048);
    for good in [
        "a",
        "client-a",
        "https://agent.example/.well-known/client.json",
        &"c".repeat(MAX_CLIENT_ID),
        "!~",
    ] {
        assert_eq!(ClientId::new(good).unwrap().as_str(), good);
    }
    for bad in [
        "",
        &"c".repeat(MAX_CLIENT_ID + 1),
        "client a",
        "client\ta",
        "client\n",
        "caf\u{e9}",
        "client\u{202e}",
        "client\u{200b}",
        "client\u{7f}",
        "client\u{0}",
        " ",
    ] {
        assert_eq!(
            ClientId::new(bad).err(),
            Some(IdentityError::BadClient),
            "{bad:?}"
        );
    }
}

#[test]
fn a_client_hash_is_the_digest_of_the_client_id_to_the_byte() {
    let a = ClientId::new("client-a").unwrap();
    assert_eq!(a.hash().as_str(), sha256_hex("client-a"));
    assert_eq!(a.hash(), ClientId::new("client-a").unwrap().hash());
    // Two ids that differ in case, a trailing slash or a character are two clients.
    for other in ["Client-a", "client-a/", "client-a ", "client_a"] {
        let other = ClientId::new(other);
        if let Ok(other) = other {
            assert_ne!(other.hash(), a.hash());
        }
    }
}

#[test]
fn the_label_is_the_name_made_safe_or_the_start_of_the_client_id() {
    let client = ClientId::new(&"c".repeat(100)).unwrap();
    assert_eq!(grant_label(Some("Review bot"), &client), "Review bot");
    assert_eq!(grant_label(None, &client), "c".repeat(LABEL_FALLBACK));
    assert_eq!(grant_label(Some(""), &client), "c".repeat(LABEL_FALLBACK));
    assert_eq!(
        grant_label(Some(" \u{200b}\u{202e} "), &client),
        "c".repeat(LABEL_FALLBACK)
    );
    assert_eq!(
        grant_label(Some("Re\u{202e}view\u{200b}"), &client),
        "Review"
    );
    assert_eq!(
        grant_label(Some(&"x".repeat(1_000)), &client)
            .chars()
            .count(),
        MAX_LABEL
    );
    // A client id is visible ASCII already, so the fallback is safe whatever it holds.
    let short = ClientId::new("tiny").unwrap();
    assert_eq!(grant_label(None, &short), "tiny");
    // A label is never empty and never longer than the bound, for any name at all.
    for name in [
        None,
        Some(""),
        Some("\n"),
        Some("\u{0}\u{1}"),
        Some("\u{1F300}"),
    ] {
        let label = grant_label(name, &short);
        assert!(
            !label.is_empty() && label.chars().count() <= MAX_LABEL,
            "{name:?}"
        );
    }
}

#[test]
fn a_cap_is_a_set_of_tiers_that_is_never_empty() {
    assert_eq!(TierCap::default(), TierCap::read_only());
    assert_eq!(TierCap::of(&[]), TierCap::read_only());
    assert_eq!(TierCap::read_only().tiers(), vec![RiskTier::Read]);
    let all = TierCap::of(&RiskTier::ALL);
    assert_eq!(all.tiers(), RiskTier::ALL.to_vec());
    // The tiers are independent, not nested: Delete without Change is a cap.
    let odd = TierCap::of(&[RiskTier::Delete]);
    assert!(
        odd.contains(RiskTier::Delete)
            && !odd.contains(RiskTier::Read)
            && !odd.contains(RiskTier::Change)
    );
    assert_eq!(
        TierCap::of(&[RiskTier::Change, RiskTier::Change]),
        TierCap::of(&[RiskTier::Change])
    );
    assert_eq!(
        TierCap::of(&[RiskTier::Change, RiskTier::Read]),
        TierCap::of(&[RiskTier::Read, RiskTier::Change])
    );
}

#[test]
fn a_cap_is_stored_as_tier_names_and_a_row_that_is_not_understood_grants_nothing_extra() {
    assert_eq!(TierCap::read_only().to_stored(), "read");
    assert_eq!(
        TierCap::of(&RiskTier::ALL).to_stored(),
        "read,change,delete"
    );
    assert_eq!(
        TierCap::of(&[RiskTier::Delete, RiskTier::Read]).to_stored(),
        "read,delete"
    );
    for cap in [
        TierCap::read_only(),
        TierCap::of(&RiskTier::ALL),
        TierCap::of(&[RiskTier::Change]),
    ] {
        assert_eq!(TierCap::from_stored(&cap.to_stored()), cap);
    }
    for junk in [
        "",
        "none",
        "READ",
        "root",
        ",",
        "read;delete",
        " read",
        "\u{0}",
    ] {
        let got = TierCap::from_stored(junk);
        assert!(
            !got.contains(RiskTier::Delete) && !got.contains(RiskTier::Change),
            "{junk:?}"
        );
        assert!(got.contains(RiskTier::Read), "{junk:?}");
    }
    // Words that are tiers count and the rest of a row counts for nothing.
    assert_eq!(
        TierCap::from_stored("change,junk"),
        TierCap::of(&[RiskTier::Change])
    );
}

#[test]
fn the_words_a_store_writes_are_stable_and_distinct() {
    let ends = [
        EndReason::SignedOut,
        EndReason::SignedOutEverywhere,
        EndReason::BackChannel,
        EndReason::Evicted,
        EndReason::PersonDisabled,
    ];
    let words: Vec<&str> = ends.iter().map(|r| r.as_str()).collect();
    assert_eq!(
        words,
        [
            "signed_out",
            "signed_out_everywhere",
            "back_channel",
            "evicted",
            "person_disabled"
        ]
    );
    let states =
        [GrantState::Pending, GrantState::Active, GrantState::Revoked].map(GrantState::as_str);
    assert_eq!(states, ["pending", "active", "revoked"]);
    let reasons = [
        RevokeReason::Revoked,
        RevokeReason::Denied,
        RevokeReason::PersonDisabled,
    ]
    .map(RevokeReason::as_str);
    assert_eq!(reasons, ["revoked", "denied", "person_disabled"]);
    let idp = [
        IdpRevoke::None,
        IdpRevoke::Queued,
        IdpRevoke::Confirmed,
        IdpRevoke::Failed,
        IdpRevoke::Cancelled,
    ]
    .map(IdpRevoke::as_str);
    assert_eq!(idp, ["none", "queued", "confirmed", "failed", "cancelled"]);
    assert!(
        GrantState::Pending.is_live()
            && GrantState::Active.is_live()
            && !GrantState::Revoked.is_live()
    );
}

#[test]
fn every_refusal_has_a_message_that_holds_no_secret() {
    let refusals = [
        IdentityError::SignupClosed,
        IdentityError::PeopleFull,
        IdentityError::Disabled,
        IdentityError::UnknownPerson,
        IdentityError::IdTaken,
        IdentityError::Unavailable,
        IdentityError::BadTime,
        IdentityError::NotAMember,
        IdentityError::BadAttempt,
        IdentityError::AttemptsFull,
        IdentityError::NoLogoutTarget,
        IdentityError::BadClient,
        IdentityError::UnknownGrant,
        IdentityError::WrongState(GrantState::Active),
        IdentityError::NotRetryable(IdpRevoke::Confirmed),
        IdentityError::GrantLimit,
    ];
    let mut seen = Vec::new();
    for refusal in &refusals {
        let text = refusal.to_string();
        assert!(!text.is_empty());
        assert!(!seen.contains(&text), "two refusals say {text:?}");
        seen.push(text);
    }
    assert_eq!(
        IdentityError::WrongState(GrantState::Revoked).to_string(),
        "the grant is revoked"
    );
    assert_eq!(
        IdentityError::NotRetryable(IdpRevoke::Cancelled).to_string(),
        "the revoke at the provider is cancelled"
    );
}
