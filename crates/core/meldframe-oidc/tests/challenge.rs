//! The `WWW-Authenticate` challenge of an agent endpoint (ADR-0022, slice 6): golden values, the quoting of every
//! value, and the proof that nothing a caller can pass reaches the header unquoted.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

mod common;

use meldframe_oidc::{
    Challenge, ChallengeError as E, INSUFFICIENT_SCOPE_DESCRIPTION, INVALID_TOKEN_DESCRIPTION,
    Resource, TierMode, TierSet, metadata_document, quoted,
};

const URL: &str = "https://meldframe.example/.well-known/oauth-protected-resource/mcp";

fn resource() -> Resource {
    Resource::new("https://meldframe.example/mcp").unwrap()
}

/// The header with the tier words required, which is where a `scope` is written.
fn header(challenge: Challenge) -> String {
    header_in(challenge, TierMode::Required)
}

fn header_in(challenge: Challenge, mode: TierMode) -> String {
    challenge.header(&resource(), mode).unwrap()
}

/// Reads one quoted-string (RFC 9110) from the start of `text`: the value with its escapes undone, and the rest.
fn unquote(text: &str) -> Option<(String, &str)> {
    let mut chars = text.strip_prefix('"')?.char_indices();
    let mut value = String::new();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((value, &text[i + 2..])),
            '\\' => value.push(chars.next()?.1),
            c => value.push(c),
        }
    }
    None
}

/// The parameters of `Bearer a="b", c="d"`: `None` when the text is not exactly that shape.
fn params(header: &str) -> Option<Vec<(String, String)>> {
    let mut rest = header.strip_prefix("Bearer ")?;
    let mut found = Vec::new();
    loop {
        let eq = rest.find("=\"")?;
        let (value, after) = unquote(&rest[eq + 1..])?;
        found.push((rest[..eq].to_owned(), value));
        match after {
            "" => return Some(found),
            _ => rest = after.strip_prefix(", ")?,
        }
    }
}

fn read() -> TierSet {
    TierSet::new(true, false, false)
}

#[test]
fn a_call_with_no_credential_is_the_golden_challenge() {
    assert_eq!(
        header(Challenge::Missing {
            scope: TierSet::none()
        }),
        format!("Bearer resource_metadata=\"{URL}\"")
    );
    // With the tier words on, the tiers the client should ask for follow.
    assert_eq!(
        header(Challenge::Missing { scope: read() }),
        format!("Bearer resource_metadata=\"{URL}\", scope=\"offline_access meldframe:read\"")
    );
}

#[test]
fn a_token_that_is_refused_is_the_golden_invalid_token_challenge() {
    assert_eq!(
        header(Challenge::InvalidToken {
            scope: TierSet::none()
        }),
        format!(
            "Bearer error=\"invalid_token\", error_description=\"The access token is not valid.\", resource_metadata=\"{URL}\""
        )
    );
    assert_eq!(
        header(Challenge::InvalidToken { scope: read() }),
        format!(
            "Bearer error=\"invalid_token\", error_description=\"The access token is not valid.\", resource_metadata=\"{URL}\", scope=\"offline_access meldframe:read\""
        )
    );
}

#[test]
fn a_tier_the_token_does_not_reach_is_the_golden_insufficient_scope_challenge() {
    let needed = TierSet::new(false, false, true);
    assert_eq!(
        header(Challenge::InsufficientScope { needed }),
        format!(
            "Bearer error=\"insufficient_scope\", error_description=\"The access token does not reach the tier this call needs.\", resource_metadata=\"{URL}\", scope=\"offline_access meldframe:read meldframe:delete\""
        )
    );
    // Several tiers: the words in the fixed order, separated by one space, in one value.
    let h = header(Challenge::InsufficientScope {
        needed: TierSet::all(),
    });
    assert!(
        h.ends_with("scope=\"offline_access meldframe:read meldframe:change meldframe:delete\""),
        "{h}"
    );
    // A challenge that says the token is short of a tier and names none says nothing: it is not made.
    let none = Challenge::InsufficientScope {
        needed: TierSet::none(),
    };
    assert_eq!(
        none.header(&resource(), TierMode::Required),
        Err(E::NoTierNamed)
    );
}

#[test]
fn the_header_reads_back_as_the_parameters_it_was_made_from() {
    let all = [
        Challenge::Missing {
            scope: TierSet::none(),
        },
        Challenge::Missing {
            scope: TierSet::all(),
        },
        Challenge::InvalidToken { scope: read() },
        Challenge::InsufficientScope {
            needed: TierSet::all(),
        },
    ];
    for challenge in all {
        let h = header(challenge);
        let p = params(&h).unwrap_or_else(|| panic!("not the shape: {h}"));
        let names: Vec<&str> = p.iter().map(|(n, _)| n.as_str()).collect();
        // Each name once, `resource_metadata` always there and equal to the address of the document.
        let mut sorted = names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len(), "{h}");
        let get = |n: &str| {
            p.iter()
                .find(|(name, _)| name == n)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get("resource_metadata"), Some(URL), "{h}");
        match challenge {
            Challenge::Missing { .. } => assert_eq!(get("error"), None),
            Challenge::InvalidToken { .. } => {
                assert_eq!(get("error"), Some("invalid_token"));
                assert_eq!(get("error_description"), Some(INVALID_TOKEN_DESCRIPTION));
            }
            Challenge::InsufficientScope { .. } => {
                assert_eq!(get("error"), Some("insufficient_scope"));
                assert_eq!(
                    get("error_description"),
                    Some(INSUFFICIENT_SCOPE_DESCRIPTION)
                );
            }
        }
        // One line, ASCII, no control character.
        assert!(h.bytes().all(|b| (0x20..=0x7e).contains(&b)), "{h:?}");
    }
}

#[test]
fn the_fixed_texts_hold_only_what_an_error_description_may() {
    // RFC 6750 section 3: %x20-21 / %x23-5B / %x5D-7E, so no quote and no backslash, and the texts say tier.
    for text in [INVALID_TOKEN_DESCRIPTION, INSUFFICIENT_SCOPE_DESCRIPTION] {
        assert!(
            text.bytes()
                .all(|b| matches!(b, 0x20 | 0x21 | 0x23..=0x5b | 0x5d..=0x7e)),
            "{text}"
        );
        assert!(text.ends_with('.') && !text.to_lowercase().contains("scope"));
    }
}

#[test]
fn a_value_is_quoted_with_the_quote_and_the_backslash_escaped() {
    assert_eq!(quoted("").as_deref(), Some("\"\""));
    assert_eq!(quoted("plain").as_deref(), Some("\"plain\""));
    assert_eq!(quoted("a\"b").as_deref(), Some("\"a\\\"b\""));
    assert_eq!(quoted("a\\b").as_deref(), Some("\"a\\\\b\""));
    assert_eq!(quoted("\\\"").as_deref(), Some("\"\\\\\\\"\""));
    assert_eq!(quoted("a b, c=d;e").as_deref(), Some("\"a b, c=d;e\""));
}

#[test]
fn a_value_that_could_end_the_header_or_start_another_is_refused() {
    for bad in [
        "a\r\nSet-Cookie: x=y",
        "a\nb",
        "a\rb",
        "a\tb",
        "a\u{0}b",
        "a\u{1b}b",
        "a\u{7f}b",
        "caf\u{e9}",
        "a\u{85}b",
        "a\u{2028}b",
        "a\u{202e}b",
        "a\u{200b}b",
        "\u{feff}",
        "\u{1f600}",
    ] {
        assert_eq!(quoted(bad), None, "{bad:?}");
    }
}

#[test]
fn what_is_quoted_reads_back_as_one_value_and_nothing_after_it() {
    // Values built to end the string early and add a parameter of their own.
    for value in [
        "x\", error=\"none",
        "x\\\", error=\"none",
        "\\",
        "\"",
        "\\\\",
        "a\" b=\"c",
        "end\\",
        "\", scope=\"meldframe:delete",
        "plain",
        "",
    ] {
        let q = quoted(value).unwrap();
        assert_eq!(
            unquote(&q),
            Some((value.to_owned(), "")),
            "{value:?} -> {q}"
        );
        // After the closing quote there is nothing that was not the value: the quoted text holds no bare quote.
        let inner = &q[1..q.len() - 1];
        let mut bare = false;
        let mut escaped = false;
        for c in inner.chars() {
            bare |= c == '"' && !escaped;
            escaped = c == '\\' && !escaped;
        }
        assert!(!bare && !escaped, "{q}");
    }
}

#[test]
fn nothing_a_caller_passes_can_reach_the_header_unquoted() {
    // The only text a caller gives is the resource, and a resource that could carry a quote, a backslash, a break or a
    // space is not made; the rest of the header is fixed words and the three tier words.
    for hostile in [
        "https://meldframe.example/mcp\"",
        "https://meldframe.example/mcp\\",
        "https://meldframe.example/mcp\r\nSet-Cookie: a=b",
        "https://meldframe.example/mcp, error=\"none\"",
        "https://meldframe.example/mcp scope=x",
        "https://meldframe.example/mcp\u{2028}",
    ] {
        assert!(Resource::new(hostile).is_err(), "{hostile:?}");
    }
}

#[test]
fn a_refusal_has_a_stable_code_that_is_its_text() {
    for (e, code) in [
        (E::NoTierNamed, "challenge_tier_missing"),
        (E::TiersOff, "challenge_tiers_off"),
        (E::Unquotable, "challenge_value_unquotable"),
    ] {
        assert_eq!((e.code(), e.to_string()), (code, code.to_owned()));
    }
}

/// The `scope` of a challenge as the words a client would ask for.
fn asked(challenge: Challenge) -> Vec<String> {
    asked_in(challenge, TierMode::Required)
}

fn asked_in(challenge: Challenge, mode: TierMode) -> Vec<String> {
    let h = header_in(challenge, mode);
    let p = params(&h).unwrap();
    let scope = p.iter().find(|(n, _)| n == "scope").map(|(_, v)| v.clone());
    scope
        .map(|s| s.split(' ').map(str::to_owned).collect())
        .unwrap_or_default()
}

/// The tiers of the token a client gets when it asks for exactly `words`, run through the real check with the tier words
/// required (the token is what Gatehouse would issue for them: the words and `openid`).
fn token_for(words: &[String]) -> Result<meldframe_oidc::AccessToken, meldframe_oidc::AccessError> {
    let scope = format!("openid {}", words.join(" "));
    common::access::check_with(TierMode::Required, &common::access::scope_of(&scope))
}

#[test]
fn a_step_up_challenge_asks_for_the_missing_tier_and_read_so_the_new_token_is_taken() {
    // Every tier a call can need, alone and together: the token a client gets for exactly the challenge's words is
    // taken by the real check (or it would be refused `invalid_token` and the client sent round again) and names the
    // tier needed.
    for bits in 1..8u8 {
        let needed = TierSet::new(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
        let words = asked(Challenge::InsufficientScope { needed });
        let token = token_for(&words).unwrap_or_else(|e| panic!("{needed:?}: {words:?}: {e}"));
        assert_eq!(
            token.claimed_tiers(),
            TierSet::new(true, needed.change(), needed.delete()),
            "{words:?}"
        );
        // A refresh token comes with it, first, once.
        assert_eq!(words[0], "offline_access", "{words:?}");
        assert_eq!(words.iter().filter(|w| *w == "offline_access").count(), 1);
    }
}

#[test]
fn a_step_up_that_names_what_the_token_holds_and_what_the_call_needs_loses_nothing() {
    // A token with Read and Change meets a call that needs Delete. The caller names the union, the client asks for
    // exactly those words, and the new token holds all three. Naming the missing tier alone would drop Change.
    let held = common::access::check_with(
        TierMode::Required,
        &common::access::scope_of("openid offline_access meldframe:read meldframe:change"),
    )
    .unwrap()
    .claimed_tiers();
    assert_eq!(held, TierSet::new(true, true, false));
    let needs_delete = TierSet::new(false, false, true);
    let union = TierSet::new(
        held.read() || needs_delete.read(),
        held.change() || needs_delete.change(),
        held.delete() || needs_delete.delete(),
    );
    let words = asked(Challenge::InsufficientScope { needed: union });
    assert_eq!(
        token_for(&words).unwrap().claimed_tiers(),
        TierSet::all(),
        "{words:?}"
    );
    let alone = asked(Challenge::InsufficientScope {
        needed: needs_delete,
    });
    assert_eq!(
        token_for(&alone).unwrap().claimed_tiers(),
        TierSet::new(true, false, true),
        "{alone:?}"
    );
}

#[test]
fn a_challenge_that_asks_for_tiers_always_asks_for_read_and_a_refresh_token() {
    for bits in 1..8u8 {
        let tiers = TierSet::new(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
        for challenge in [
            Challenge::Missing { scope: tiers },
            Challenge::InvalidToken { scope: tiers },
        ] {
            let words = asked(challenge);
            assert!(token_for(&words).is_ok(), "{challenge:?}: {words:?}");
            assert_eq!(words[0], "offline_access");
            // Nothing is asked for beyond the tiers the caller named and Read.
            assert_eq!(
                TierSet::from_words(&words),
                TierSet::new(true, tiers.change(), tiers.delete())
            );
        }
    }
    // The scope with a Delete tier alone is the golden one.
    assert_eq!(
        header(Challenge::Missing {
            scope: TierSet::new(false, false, true)
        }),
        format!(
            "Bearer resource_metadata=\"{URL}\", scope=\"offline_access meldframe:read meldframe:delete\""
        )
    );
}

#[test]
fn with_the_tier_words_off_no_scope_is_written_whatever_the_caller_passes() {
    // The metadata advertises `offline_access` only then, and Gatehouse refuses a request for a scope it does not
    // serve, so a `scope` written here would break the sign-in of every client that follows it.
    for tiers in [TierSet::none(), read(), TierSet::all()] {
        for challenge in [
            Challenge::Missing { scope: tiers },
            Challenge::InvalidToken { scope: tiers },
        ] {
            let h = header_in(challenge, TierMode::Off);
            assert!(!h.contains("scope"), "{h}");
            assert!(asked_in(challenge, TierMode::Off).is_empty());
        }
    }
    assert_eq!(
        header_in(
            Challenge::Missing {
                scope: TierSet::all()
            },
            TierMode::Off
        ),
        format!("Bearer resource_metadata=\"{URL}\"")
    );
    assert_eq!(
        header_in(Challenge::InvalidToken { scope: read() }, TierMode::Off),
        format!(
            "Bearer error=\"invalid_token\", error_description=\"The access token is not valid.\", resource_metadata=\"{URL}\""
        )
    );
}

#[test]
fn with_the_tier_words_off_an_insufficient_scope_is_no_challenge() {
    // No tier word is advertised, so a challenge could ask for nothing a client can follow: the caller answers a plain
    // 403. This holds for every set, and before the check that a set is not empty.
    for bits in 0..8u8 {
        let needed = TierSet::new(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
        assert_eq!(
            Challenge::InsufficientScope { needed }.header(&resource(), TierMode::Off),
            Err(E::TiersOff),
            "{needed:?}"
        );
    }
}

#[test]
fn every_word_a_challenge_asks_for_is_one_the_metadata_advertises() {
    let doc =
        metadata_document(&resource(), "https://gatehouse.example", TierMode::Required).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&doc).unwrap();
    let supported: Vec<&str> = doc["scopes_supported"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_str().unwrap())
        .collect();
    for bits in 1..8u8 {
        let t = TierSet::new(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
        for challenge in [
            Challenge::Missing { scope: t },
            Challenge::InvalidToken { scope: t },
            Challenge::InsufficientScope { needed: t },
        ] {
            for word in asked(challenge) {
                assert!(supported.contains(&word.as_str()), "{word}");
            }
        }
    }
}
