//! The file and the actor a page connects as: the defaults of the desktop, and nothing that is not a protocol id.

use meldframe_web_rune::target::{DEFAULT_ACTOR, DEFAULT_FILE, MAX_NAME, target};

#[test]
fn an_address_with_no_file_or_actor_is_the_default_of_the_desktop() {
    for (file, actor) in [(None, None), (Some(""), Some(""))] {
        let t = target(file, actor).expect("the default");
        assert_eq!(
            (t.file.as_str(), t.actor.as_str()),
            (DEFAULT_FILE, DEFAULT_ACTOR)
        );
    }
    let t = target(Some("f_1.x"), Some("agent:other")).expect("names");
    assert_eq!(
        (t.file.as_str(), t.actor.as_str()),
        ("f_1.x", "agent:other")
    );
}

#[test]
fn a_name_that_is_not_an_id_is_refused_naming_what_it_was() {
    let long = "a".repeat(MAX_NAME + 1);
    // A name of only dots is a valid id, but a browser reads `/v1/files/..` (and `%2e%2e`) as the parent path.
    for bad in [
        ".",
        "..",
        "...",
        "a/b",
        "a b",
        "../x",
        "é",
        "a?b=c",
        "a\nb",
        long.as_str(),
    ] {
        let e = target(Some(bad), None).expect_err(bad);
        assert!(e.contains("file"), "{e}");
        let e = target(None, Some(bad)).expect_err(bad);
        assert!(e.contains("actor"), "{e}");
    }
    assert!(target(Some(&"a".repeat(MAX_NAME)), None).is_ok());
    assert!(target(Some("a.."), None).is_ok() && target(Some(".a"), None).is_ok());
}
