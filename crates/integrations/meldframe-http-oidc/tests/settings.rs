//! What the settings accept and refuse, that an https issuer gets a clear word, and that no secret is ever printed.

mod common;

use common::stub::{self, Stub};
use common::*;
use meldframe_http_oidc::{MAX_SECRET, MAX_TIMEOUT, OidcClient, Secret, Settings, SettingsError};
use std::time::Duration;

fn issuer(url: &str) -> Result<Settings, SettingsError> {
    Settings::new(url, WEB, SECRET, REDIRECT)
}

#[test]
fn the_issuers_that_can_be_called_are_http_on_loopback_and_nothing_else() {
    for url in [
        "http://127.0.0.1",
        "http://127.0.0.1:8080",
        "http://127.0.0.1:1",
        "http://127.0.0.1:65535",
        "http://localhost",
        "http://localhost:9000",
        "http://localhost:9000/realms/meld",
        "http://127.0.0.1:8080/",
        "http://[::1]:9000",
        "http://[::1]",
    ] {
        let settings = issuer(url).unwrap_or_else(|e| panic!("{url}: {e}"));
        assert_eq!(settings.issuer(), url, "the issuer is kept to the byte");
    }
}

#[test]
fn an_https_issuer_is_taken_for_a_name_and_for_nothing_else() {
    for url in [
        "https://gatehouse.example",
        "https://gatehouse.example/",
        "https://gatehouse.example:8443/tenant",
        "https://identity.azfirazka.com/api/auth",
    ] {
        assert!(issuer(url).is_ok(), "{url}");
    }
    for url in [
        "https://127.0.0.1:8443",
        "https://localhost",
        "https://GATEHOUSE.example/x?y=1#z",
        "https://user:pw@gatehouse.example",
        "https://",
        "https://not a host",
    ] {
        assert_eq!(issuer(url).unwrap_err(), SettingsError::Issuer, "{url}");
    }
    // The words do not repeat the address that was given.
    let words = SettingsError::Issuer.to_string();
    assert!(!words.contains("gatehouse"), "{words}");
}

#[test]
fn an_issuer_that_is_not_a_plain_address_on_loopback_is_refused() {
    for url in [
        "",
        " ",
        "127.0.0.1",
        "localhost:8080",
        "//127.0.0.1",
        "http://",
        "http:///x",
        "ftp://127.0.0.1",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "HTTP://127.0.0.1",
        "http://example.com",
        "http://gatehouse.example:8080",
        "http://10.0.0.1",
        "http://192.168.1.1:8080",
        "http://127.0.0.2",
        "http://0.0.0.0",
        "http://0:80",
        "http://2130706433",
        "http://0x7f.0.0.1",
        "http://127.1",
        "http://[::2]",
        "http://[::ffff:127.0.0.1]",
        "http://localhost.example",
        "http://127.0.0.1.example",
        "http://127.0.0.1:0",
        "http://127.0.0.1:65536",
        "http://127.0.0.1:99999",
        "http://127.0.0.1:-1",
        "http://127.0.0.1:abc",
        "http://127.0.0.1:",
        "http://user@127.0.0.1",
        "http://user:pw@127.0.0.1",
        "http://127.0.0.1?x=1",
        "http://127.0.0.1/?x=1",
        "http://127.0.0.1/#frag",
        "http://127.0.0.1/%2e%2e",
        "http://127.0.0.1/a b",
        "http://127.0.0.1/a\tb",
        "http://127.0.0.1/a\nb",
        "http://127.0.0.1/\u{e9}",
        "http://127.0.0.1/\u{202e}x",
        "http://127.0.0.1\\x",
        "http://127.0.0.1/a\\b",
        " http://127.0.0.1",
        "http://127.0.0.1 ",
    ] {
        let got = issuer(url);
        assert_eq!(got.err(), Some(SettingsError::Issuer), "{url:?}");
    }
}

#[test]
fn the_issuer_has_a_longest_size_like_every_address() {
    let at = |n: usize| {
        format!(
            "http://127.0.0.1:8080/{}",
            "a".repeat(n - "http://127.0.0.1:8080/".len())
        )
    };
    assert!(issuer(&at(2048)).is_ok());
    assert_eq!(issuer(&at(2049)).unwrap_err(), SettingsError::Issuer);
}

#[test]
fn the_client_id_is_visible_ascii_of_a_bounded_size() {
    let with = |id: &str| Settings::new("http://127.0.0.1:1", id, SECRET, REDIRECT);
    for good in [
        "a",
        "mf_web_client",
        "id-with.dots_and~tildes",
        &"x".repeat(2048),
    ] {
        assert!(with(good).is_ok(), "{}", good.len());
    }
    for bad in [
        "",
        "has space",
        "tab\t",
        "new\nline",
        "\u{e9}",
        "\u{1f600}",
        "nul\0",
        "del\u{7f}",
        &"x".repeat(2049),
    ] {
        assert_eq!(with(bad).unwrap_err(), SettingsError::ClientId, "{bad:?}");
    }
}

#[test]
fn the_client_secret_is_text_of_a_bounded_size_with_no_control_character() {
    let with = |secret: &str| Settings::new("http://127.0.0.1:1", WEB, secret, REDIRECT);
    for good in [
        "s",
        "a-secret with spaces ",
        " leading and trailing ",
        "caf\u{e9} \u{1f600}",
        &"s".repeat(MAX_SECRET),
    ] {
        assert!(with(good).is_ok(), "{good:?}");
    }
    for bad in [
        "",
        "new\nline",
        "cr\r",
        "tab\t",
        "nul\0",
        "del\u{7f}",
        "esc\u{1b}",
        "\u{85}",
        &"s".repeat(MAX_SECRET + 1),
    ] {
        assert_eq!(with(bad).unwrap_err(), SettingsError::Secret, "{bad:?}");
        assert_eq!(Secret::new(bad).err(), Some(SettingsError::Secret));
    }
    assert_eq!(MAX_SECRET, 1024);
}

#[test]
fn the_redirect_address_is_a_plain_address_and_may_be_https() {
    let with = |uri: &str| Settings::new("http://127.0.0.1:1", WEB, SECRET, uri);
    for good in [
        "https://meldframe.example/v1/auth/callback",
        "https://meldframe.example:8443/cb",
        "http://127.0.0.1:8080/v1/auth/callback",
        "http://localhost/cb",
    ] {
        assert_eq!(with(good).unwrap().redirect_uri(), good);
    }
    for bad in [
        "",
        "/v1/auth/callback",
        "meldframe.example/cb",
        "javascript:alert(1)",
        "https://meldframe.example/cb?x=1",
        "https://meldframe.example/cb#f",
        "https://user@meldframe.example/cb",
        "https://meldframe.example/c b",
        "http://meldframe.example/cb",
        "https://127.0.0.1/cb",
        "https://localhost/cb",
        "https://MELDFRAME.example/cb",
    ] {
        assert_eq!(
            with(bad).unwrap_err(),
            SettingsError::RedirectUri,
            "{bad:?}"
        );
    }
}

#[test]
fn the_time_limit_is_five_seconds_unless_it_is_made_shorter() {
    let settings = issuer("http://127.0.0.1:1").unwrap();
    assert_eq!(MAX_TIMEOUT, Duration::from_secs(5));
    assert!(format!("{settings:?}").contains("5s"), "{settings:?}");
    let shorter = settings
        .clone()
        .timeout(Duration::from_millis(250))
        .unwrap();
    assert!(format!("{shorter:?}").contains("250ms"));
    assert_eq!(
        settings.timeout(Duration::from_millis(5001)).unwrap_err(),
        SettingsError::Timeout
    );
}

#[test]
fn no_error_repeats_what_it_was_given() {
    let secretish = "hunter2-very-secret";
    for error in [
        Settings::new("http://example.com/hunter2", WEB, SECRET, REDIRECT).unwrap_err(),
        Settings::new("https://hunter2.example:0", WEB, SECRET, REDIRECT).unwrap_err(),
        Settings::new("http://127.0.0.1:1", "hunter2 id", SECRET, REDIRECT).unwrap_err(),
        Settings::new("http://127.0.0.1:1", WEB, "", REDIRECT).unwrap_err(),
        Settings::new("http://127.0.0.1:1", WEB, SECRET, "hunter2").unwrap_err(),
        Secret::new("tab\t-hunter2").unwrap_err(),
    ] {
        let shown = format!("{error} {error:?}");
        assert!(
            !shown.contains(secretish) && !shown.contains("hunter2"),
            "{shown}"
        );
        assert!(!shown.is_empty());
    }
    for error in [
        SettingsError::Issuer,
        SettingsError::TrustRoot,
        SettingsError::PinnedHost,
        SettingsError::ClientId,
        SettingsError::Secret,
        SettingsError::RedirectUri,
        SettingsError::Timeout,
        SettingsError::HttpClient,
        SettingsError::NoCaCertificates,
    ] {
        assert!(error.to_string().len() > 20, "{error:?}");
    }
}

#[test]
fn the_secret_is_never_printed() {
    let settings = Settings::new("http://127.0.0.1:1", WEB, SECRET, REDIRECT).unwrap();
    for shown in [
        format!("{settings:?}"),
        format!("{settings:#?}"),
        format!("{:?}", Secret::new(SECRET).unwrap()),
        format!("{:#?}", Secret::new(SECRET).unwrap()),
        format!(
            "{:?}",
            OidcClient::new(settings.clone(), SystemClockForTest::arc()).unwrap()
        ),
    ] {
        assert!(!shown.contains(SECRET), "{shown}");
        assert!(!shown.contains("secret-of-the"), "{shown}");
    }
    assert_eq!(
        format!("{:?}", Secret::new(SECRET).unwrap()),
        "Secret(<redacted>)"
    );
    assert!(format!("{settings:?}").contains("redacted"));
}

/// The system clock, for a test that only builds a client.
struct SystemClockForTest;

impl SystemClockForTest {
    fn arc() -> std::sync::Arc<dyn meldframe_http_oidc::Clock> {
        std::sync::Arc::new(meldframe_http_oidc::SystemClock)
    }
}

#[tokio::test]
async fn a_client_calls_nothing_until_it_is_asked() {
    let stub = Stub::start(|_| stub::json(200, "{}")).await;
    let time = Time::at(NOW);
    let client = client(&stub.issuer, &time);
    let _clone = client.clone();
    assert_eq!(client.requests_made(), 0);
    assert_eq!(stub.count(), 0);
    assert_eq!(client.settings().issuer(), stub.issuer);
    assert_eq!(client.settings().client_id(), WEB);
    assert_eq!(client.settings().redirect_uri(), REDIRECT);
}

#[tokio::test]
async fn the_system_clock_reads_the_time_of_the_day() {
    use meldframe_http_oidc::{Clock, SystemClock};
    let before = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let read = SystemClock.now();
    let after = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!(
        before <= read && read <= after + 1,
        "{before} {read} {after}"
    );
}
