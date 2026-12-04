use super::*;

fn file(parts: &[&str]) -> Result<Target, Refusal> {
    Ok(Target::File(parts.iter().map(|s| s.to_string()).collect()))
}

#[test]
fn the_root_and_plain_files() {
    assert_eq!(parse("/"), Ok(Target::Root));
    assert_eq!(parse("/index.html"), file(&["index.html"]));
    assert_eq!(
        parse("/assets/index-AbCd1234.js"),
        file(&["assets", "index-AbCd1234.js"])
    );
}

#[test]
fn a_trailing_slash_names_a_directory() {
    assert_eq!(parse("/assets/"), Ok(Target::Directory));
    assert_eq!(parse("/a/b/"), Ok(Target::Directory));
}

#[test]
fn escapes_are_decoded_one_segment_at_a_time() {
    assert_eq!(parse("/a%20b.txt"), file(&["a b.txt"]));
    assert_eq!(parse("/%41.txt"), file(&["A.txt"]));
    assert_eq!(parse("/%c3%a9.txt"), file(&["\u{e9}.txt"]));
    // A plus is a plus: only a query string reads it as a space.
    assert_eq!(parse("/a+b"), file(&["a+b"]));
}

#[test]
fn dot_segments_are_malformed_however_they_are_written() {
    for bad in [
        "/..",
        "/.",
        "/../etc/passwd",
        "/a/../b",
        "/a/./b",
        "/%2e%2e/x",
        "/%2E%2E/x",
        "/.%2e/x",
        "/%2e./x",
        "/%2e/x",
        "/a/%2e%2e/%2e%2e/x",
    ] {
        assert_eq!(parse(bad), Err(Refusal::Malformed), "{bad}");
    }
}

#[test]
fn separators_in_any_spelling_are_malformed() {
    for bad in [
        "/..%2fx",
        "/..%2Fx",
        "/a%2fb",
        "/a%5cb",
        "/a%5Cb",
        "/a\\b",
        "/..\\x",
        "/%5c..%5cx",
        "//x",
        "/a//b",
        "/%2f",
        "/a%00b",
        "/%00",
        "/a:b",
        "/c%3a",
        "/C:/x",
    ] {
        assert_eq!(parse(bad), Err(Refusal::Malformed), "{bad}");
    }
}

#[test]
fn controls_and_bad_escapes_are_malformed() {
    for bad in [
        "/a\0b",
        "/a\nb",
        "/a\rb",
        "/a\tb",
        "/%0a",
        "/%0d%0aSet-Cookie:x",
        "/%7f",
        "/%c2%85",
        "/%",
        "/%4",
        "/%zz",
        "/a%2",
        "/%g1",
        "/%c3",
        "/%ff",
        "/%c0%af",
        "/%e0%80%af",
        "/%c0%ae%c0%ae/x",
    ] {
        assert_eq!(parse(bad), Err(Refusal::Malformed), "{bad:?}");
    }
}

#[test]
fn a_path_that_does_not_start_with_a_slash_is_malformed() {
    for bad in ["", "index.html", "*", "http://x/y"] {
        assert_eq!(parse(bad), Err(Refusal::Malformed), "{bad:?}");
    }
}

#[test]
fn dot_files_are_hidden_not_malformed() {
    for hidden in [
        "/.env",
        "/.git/config",
        "/.well-known",
        "/assets/.hidden",
        "/%2eenv",
        "/.vite/manifest.json",
    ] {
        assert_eq!(parse(hidden), Err(Refusal::Hidden), "{hidden}");
    }
    // A dot inside a name is a name.
    assert_eq!(parse("/a.b"), file(&["a.b"]));
    assert_eq!(parse("/a..b"), file(&["a..b"]));
    assert_eq!(parse("/a."), file(&["a."]));
}

#[test]
fn a_malformed_segment_wins_over_a_hidden_one_before_it_is_read() {
    // Left to right: the first bad segment decides, so the answer never depends on what is on disk.
    assert_eq!(parse("/.git/%zz"), Err(Refusal::Hidden));
    assert_eq!(parse("/%zz/.git"), Err(Refusal::Malformed));
}

#[test]
fn length_limits() {
    let long = format!("/{}", "a".repeat(MAX_PATH));
    assert_eq!(parse(&long), Err(Refusal::TooLong));
    let ok = format!("/{}", "a".repeat(MAX_PATH - 1));
    assert!(parse(&ok).is_ok());
    let deep = format!("/{}", vec!["a"; MAX_SEGMENTS + 1].join("/"));
    assert_eq!(parse(&deep), Err(Refusal::TooLong));
    let edge = format!("/{}", vec!["a"; MAX_SEGMENTS].join("/"));
    assert!(parse(&edge).is_ok());
}
