//! A link someone activated on the page (E8.4.2, box 2: the app's link rule). The glue is checked here against a fake of the
//! page's two ways to open a link, because the real ones are wasm only. The sources of the page and of the shell are read too
//! (code only, comments and spaces left out, as `scene.rs` reads them), for what the page renders and activates: a link is made
//! only from the page's own address and its constant route, never from text that came from the app or from a model, and the one
//! way a link is opened at run time goes through the rule.

mod common;

use common::{code_of, text_of};
use meldframe_browser_io::{IoError, NameRefused};
use meldframe_text::LinkRefused;
use meldframe_web_rune::bridge::{LinkTarget, NotOpened, open, words_of};
use std::cell::RefCell;

const PAGE: &str = "https://app.example.org";
const SHELL: [&str; 9] = [
    "src/bridge.rs",
    "src/export_io.rs",
    "src/intake.rs",
    "src/io.rs",
    "src/lib.rs",
    "src/live.rs",
    "src/poll.rs",
    "src/scene.rs",
    "src/web.rs",
];
const SCRIPTS: [&str; 3] = ["web/boot.js", "web/support.js", "web/unsupported.js"];

/// A fake of the page's two ways to open a link: it keeps what it was asked to open, or answers that the browser did not do it.
#[derive(Default)]
struct Fake {
    navigated: RefCell<Vec<String>>,
    tabs: RefCell<Vec<String>>,
    refused: bool,
}

impl LinkTarget for Fake {
    fn navigate(&self, link: &str) -> Result<(), IoError> {
        self.keep(&self.navigated, link)
    }

    fn open_tab(&self, link: &str) -> Result<(), IoError> {
        self.keep(&self.tabs, link)
    }
}

impl Fake {
    fn keep(&self, opened: &RefCell<Vec<String>>, link: &str) -> Result<(), IoError> {
        if self.refused {
            return Err(IoError::Browser);
        }
        opened.borrow_mut().push(link.to_owned());
        Ok(())
    }

    fn nothing_reached_the_browser(&self) -> bool {
        self.navigated.borrow().is_empty() && self.tabs.borrow().is_empty()
    }
}

#[test]
fn a_link_whose_text_came_from_a_model_is_refused_before_the_browser_is_asked() {
    // The page's own, another origin, a hostile address, an empty text: where the text came from decides first.
    for link in [
        "https://app.example.org/file",
        "/",
        "https://docs.example.org/",
        "javascript:alert(1)",
        "",
    ] {
        let fake = Fake::default();
        let not_opened = open(link, PAGE, "model", &fake).expect_err("never opened");
        assert_eq!(not_opened, NotOpened::FromModel, "{link:?}");
        assert_eq!(not_opened.words(), "a link from a model is not opened");
        assert!(fake.nothing_reached_the_browser(), "{link:?}");
    }
}

#[test]
fn a_persons_link_of_the_pages_own_origin_is_gone_to_in_the_page_and_no_tab_opens() {
    let fake = Fake::default();
    assert_eq!(open("/?file=x", PAGE, "person", &fake), Ok(()));
    assert_eq!(
        open("https://app.example.org/file", PAGE, "person", &fake),
        Ok(())
    );
    assert_eq!(
        *fake.navigated.borrow(),
        ["/?file=x", "https://app.example.org/file"]
    );
    assert!(fake.tabs.borrow().is_empty());
}

#[test]
fn a_persons_link_of_another_origin_is_opened_in_a_tab() {
    let fake = Fake::default();
    assert_eq!(
        open("https://docs.example.org/", PAGE, "person", &fake),
        Ok(())
    );
    assert_eq!(*fake.tabs.borrow(), ["https://docs.example.org/"]);
    assert!(fake.navigated.borrow().is_empty());
}

#[test]
fn an_address_the_rule_refuses_reaches_nothing_and_is_said_in_fixed_words() {
    for (link, reason) in [
        ("", LinkRefused::Empty),
        ("javascript:alert(1)", LinkRefused::Scheme),
        ("//evil.example/x", LinkRefused::Scheme),
        ("https://good.example@evil.example/", LinkRefused::Authority),
        ("https://127.0.0.1/", LinkRefused::Host),
        ("https://exa\u{202e}mple.org/", LinkRefused::NotPlain),
    ] {
        let fake = Fake::default();
        let not_opened = open(link, PAGE, "person", &fake).expect_err(link);
        assert_eq!(
            not_opened,
            NotOpened::Io(IoError::LinkRefused(reason)),
            "{link:?}"
        );
        assert_eq!(
            not_opened.words(),
            "the address is not a link that may be opened",
            "{link:?}"
        );
        assert!(fake.nothing_reached_the_browser(), "{link:?}");
    }
}

#[test]
fn a_link_that_only_looks_like_the_pages_own_is_refused_and_the_page_does_not_move() {
    // The page's own host in the text, and elsewhere in a browser: a name in front of the host, and a backslash, which a
    // browser reads as the second slash of another host.
    for (link, reason) in [
        (
            "https://app.example.org@evil.example/",
            LinkRefused::Authority,
        ),
        ("/\\evil.example", LinkRefused::Scheme),
    ] {
        let fake = Fake::default();
        let not_opened = open(link, PAGE, "person", &fake).expect_err(link);
        assert_eq!(
            not_opened,
            NotOpened::Io(IoError::LinkRefused(reason)),
            "{link:?}"
        );
        assert!(fake.nothing_reached_the_browser(), "{link:?}");
    }
}

#[test]
fn a_source_that_is_neither_model_nor_person_opens_nothing() {
    for source in ["", "Model", "agent", "person ", "people"] {
        let fake = Fake::default();
        let not_opened = open("https://docs.example.org/", PAGE, source, &fake)
            .expect_err("a source that is not named opens nothing");
        assert_eq!(not_opened, NotOpened::Source, "{source:?}");
        assert!(fake.nothing_reached_the_browser(), "{source:?}");
    }
}

#[test]
fn what_the_browser_did_not_do_is_told_in_the_words_of_the_bridge() {
    let fake = Fake {
        refused: true,
        ..Default::default()
    };
    assert_eq!(
        open("https://docs.example.org/", PAGE, "person", &fake),
        Err(NotOpened::Io(IoError::Browser))
    );
    assert_eq!(
        NotOpened::Io(IoError::Browser).words(),
        "the browser did not allow it"
    );
    // The words of a call the browser's I/O did not make are fixed, one for each.
    assert_eq!(
        words_of(&IoError::Unavailable),
        "there is no such thing in this browser"
    );
    assert_eq!(
        words_of(&IoError::Refused(NameRefused::Empty)),
        "the name or the type was refused"
    );
    assert_eq!(
        words_of(&IoError::LinkRefused(LinkRefused::Scheme)),
        "the address is not a link that may be opened"
    );
}

#[test]
fn the_one_way_a_link_is_opened_at_run_time_goes_through_the_rule() {
    let shell: String = SHELL.iter().map(|file| code_of(file)).collect();
    // Defined once and called by nothing of the shell: no link opens by itself.
    assert_eq!(shell.matches("io_open(").count(), 1);
    let io = code_of("src/io.rs");
    assert!(io.contains("bridge::open(link,&origin,source,&crate::bridge::Page)"));
    // The page's own origin is read by the shell from the page, so a caller cannot name another one.
    assert!(io.contains("w.location().origin()"));
    // The two ways to the browser are each written once, in the page's target, and reached only past the rule.
    assert_eq!(shell.matches("open_checked(").count(), 1);
    assert_eq!(shell.matches(".assign(").count(), 1);
    // The shell reads no link itself: the rule is the app layer's and its reading is the text crate's.
    for own in ["check_url(", "same_origin(", "check_text(", "LinkRefused::"] {
        assert!(!shell.contains(own), "the shell reads a link itself: {own}");
    }
}

#[test]
fn the_page_makes_a_link_only_from_its_own_address_and_its_constant_route() {
    let page: String = SCRIPTS.iter().map(|file| code_of(file)).collect();
    let boot = code_of("web/boot.js");
    // Two links, both of the page's own origin: the page's own address, and the sign-in route with that address behind it.
    assert_eq!(page.matches("createElement('a')").count(), 1);
    assert_eq!(page.matches(".href=").count(), 2);
    assert!(boot.contains("link.href=href;"));
    assert!(boot.contains("'Tryagain',location.pathname+location.search);"));
    assert!(boot.contains("'/v1/auth/login?return_to='+encodeURIComponent(here),"));
    let refused_page = code_of("web/unsupported.js");
    assert!(refused_page.contains(r"link.href=`./?${query}`;"));
    // Nothing else of the page's own scripts opens a tab, writes markup or calls the shell for a link: the one tab that can
    // be opened is the bridge's, behind the rule, with no way back and no word of where the person came from.
    for own in [
        "window.open(",
        "innerHTML",
        "insertAdjacentHTML",
        "outerHTML",
        "document.write",
        "srcdoc",
        "io_open(",
    ] {
        assert!(
            !page.contains(own),
            "the page opens a link or reads markup itself: {own}"
        );
    }
    let glue = code_of("../../crates/os/meldframe-browser-io/js/io.js");
    assert_eq!(glue.matches("window.open(").count(), 1);
    assert!(glue.contains("window.open(url,'_blank','noopener,noreferrer');"));
}

#[test]
fn every_link_of_the_pages_files_is_of_the_pages_own_origin_or_the_builds_own_constant() {
    // The address of the standard web editor is a constant of the deployment (`MELDFRAME_STANDARD_EDITOR_URL`, checked by
    // `build.sh`), which the build writes in place of its mark, or the link is not written at all.
    let mut found = 0;
    for file in [
        "web/index.html",
        "web/unsupported-firefox.html",
        "web/unsupported-mobile.html",
    ] {
        let html = text_of(file);
        for at in html.match_indices("href=\"").map(|(at, _)| at) {
            let rest = &html[at + "href=\"".len()..];
            let href = rest.split('"').next().unwrap_or("");
            assert!(
                [
                    "page.css",
                    "unsupported.css",
                    "./?unsupported=ignore",
                    "@STANDARD_EDITOR_URL@"
                ]
                .contains(&href),
                "{file}: a link that is not of the page's own origin: {href:?}"
            );
            found += 1;
        }
    }
    // A sheet for each page, two ways back into the build and two links to the standard web editor.
    assert_eq!(found, 7);
}
