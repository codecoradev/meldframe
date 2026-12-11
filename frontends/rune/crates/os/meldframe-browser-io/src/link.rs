//! The one way to make a link the bridge opens in another tab, and what that holds.
//!
//! What holds, and what does not. A [`Link`] is made from a `&'static str` ([`Link::from_constant`]), which the type holds a borrowed
//! text of the run (a `String` of a model's words, a file's) out of (a `compile_fail` doctest below holds that), and the workspace's
//! clippy configuration forbids `leak` (`frontends/rune/clippy.toml`), the one way to make such a text `'static`. Both are conventions
//! that a determined programmer can step round; what is left then is the rule alone.
//!
//! The rule of a link's text is `meldframe-text`'s, because the app layer, which cannot depend on a crate of this workspace, reads a
//! link with the same functions: [`meldframe_text::check_url`] is the rule of an address that may be opened in another tab, and it
//! runs on every [`Link`] that is made; [`meldframe_text::check_text`] and [`meldframe_text::same_origin`] read the rest. On top of them
//! the app layer's link rule (`meldframe-app`, `link_rule`) decides whether a link may be opened at all, from where its text came from:
//! the rule here is the second look, at the address, in the one place a tab is opened, and the permission is the app layer's.
//! No code of the shell makes a link from text it was given. Text of the run reaches a tab by one way only, `open_checked`
//! (wasm only, in `web.rs`), and `io_open` of `meldframe-web-rune` calls it after the app layer's rule said the link may be opened
//! and is of another origin; for a leaked string or a caller that steps round that, the rule is all there is.

use meldframe_text::{LinkRefused, check_url};

/// A link that passed [`check_url`], made from a constant of the program (see the top of this module for what that holds).
///
/// ```compile_fail
/// // A borrowed text of the run is not `'static`, so it is not taken.
/// let text = String::from("https://docs.example.org/");
/// let _ = meldframe_browser_io::Link::from_constant(&text);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link(&'static str);

impl Link {
    /// The link of a constant, if it passes the rule.
    pub fn from_constant(url: &'static str) -> Result<Link, LinkRefused> {
        check_url(url).map(|()| Link(url))
    }

    /// The URL, as it was written.
    pub fn as_str(&self) -> &'static str {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_made_of_a_constant_that_passes_and_keeps_it_as_written() {
        let link = Link::from_constant("https://docs.example.org/a").expect("a link");
        assert_eq!(link.as_str(), "https://docs.example.org/a");
        assert_eq!(
            Link::from_constant("javascript:alert(1)"),
            Err(LinkRefused::Scheme)
        );
    }

    #[test]
    #[allow(clippy::disallowed_methods)]
    fn a_leaked_string_is_static_and_so_is_not_kept_out_by_the_type_but_the_rule_runs_on_it() {
        // `String::leak` makes a `&'static str` of a text of the run, which the type cannot tell from a constant: the workspace's
        // clippy configuration forbids the call, and the rule below is what holds when it is made anyway.
        assert_eq!(
            Link::from_constant(String::from("javascript:alert(1)").leak()),
            Err(LinkRefused::Scheme)
        );
        assert_eq!(
            Link::from_constant(String::from("https://x.localhost/").leak()),
            Err(LinkRefused::Host)
        );
        assert!(
            Link::from_constant(String::from("https://docs.example.org/x").leak()).is_ok(),
            "a plain https link passes whatever made it"
        );
    }
}
