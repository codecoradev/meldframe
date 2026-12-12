//! The page's side of the browser I/O bridge: it opens a link in a tab only after the app layer's rule allows it.
//!
//! What holds, and what does not. The app layer's link rule decides first (`meldframe_app::link_rule`), and a link it
//! lets through goes to the page's own address or to another tab. The words of a call the browser's I/O did not make are
//! here too. No rule is: the decision is the app layer's, the reading of the link is `meldframe-text`'s, and the tab is
//! the bridge's (`meldframe-browser-io`).

use meldframe_app::link_rule::{LinkSource, Opening, Refusal, may_open};
use meldframe_browser_io::IoError;
#[cfg(target_arch = "wasm32")]
use meldframe_browser_io::open_checked;

/// The words of a call the browser's I/O did not make: fixed, so that a hostile name or address is never said back.
pub fn words_of(error: &IoError) -> &'static str {
    match error {
        IoError::Unavailable => "there is no such thing in this browser",
        IoError::Refused(_) => "the name or the type was refused",
        IoError::LinkRefused(_) => "the address is not a link that may be opened",
        IoError::Browser => "the browser did not allow it",
    }
}

/// Why the page did not open a link someone activated.
#[derive(Debug, PartialEq, Eq)]
pub enum NotOpened {
    /// The source named is neither `model` nor `person`.
    Source,
    /// The text of the link came from a model.
    FromModel,
    /// The address was refused, by the link rule or by the bridge's second look, or the browser did not do what it was asked.
    Io(IoError),
}

impl NotOpened {
    /// The words of it: fixed, and never holding the link.
    pub fn words(&self) -> &'static str {
        match self {
            NotOpened::Source => "the source of the link is not known: model or person",
            NotOpened::FromModel => "a link from a model is not opened",
            NotOpened::Io(error) => words_of(error),
        }
    }
}

/// What the page does with a link the rule let through.
pub trait LinkTarget {
    /// Go to a link of the page's own origin, in this page.
    fn navigate(&self, link: &str) -> Result<(), IoError>;
    /// Open a link of another origin in another tab.
    fn open_tab(&self, link: &str) -> Result<(), IoError>;
}

/// The source of the text of a link as the page names it: `model` or `person`. Any other word is none, and nothing is opened.
fn source_of(word: &str) -> Option<LinkSource> {
    match word {
        "model" => Some(LinkSource::Model),
        "person" => Some(LinkSource::Person),
        _ => None,
    }
}

/// Open `link`, whose text came from `source`, because someone activated it on the page of `origin`. The app layer's rule decides
/// ([`may_open`]); what it lets through goes to `target`, and nothing reaches the browser before it has said so.
pub fn open(
    link: &str,
    origin: &str,
    source: &str,
    target: &impl LinkTarget,
) -> Result<(), NotOpened> {
    let Some(source) = source_of(source) else {
        return Err(NotOpened::Source);
    };
    let opening = match may_open(link, origin, source) {
        Ok(opening) => opening,
        Err(Refusal::FromModel) => return Err(NotOpened::FromModel),
        Err(Refusal::Address(refused)) => {
            return Err(NotOpened::Io(IoError::LinkRefused(refused)));
        }
    };
    let opened = match opening {
        Opening::Navigate => target.navigate(link),
        Opening::NewTab => target.open_tab(link),
    };
    opened.map_err(NotOpened::Io)
}

/// The page itself: a link of its own origin is gone to in this page, and a link of another origin goes to the bridge, which looks
/// at the address again in the one place a tab is opened.
#[cfg(target_arch = "wasm32")]
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Page;

#[cfg(target_arch = "wasm32")]
impl LinkTarget for Page {
    fn navigate(&self, link: &str) -> Result<(), IoError> {
        let location = web_sys::window()
            .map(|w| w.location())
            .ok_or(IoError::Browser)?;
        location.assign(link).map_err(|_| IoError::Browser)
    }

    fn open_tab(&self, link: &str) -> Result<(), IoError> {
        open_checked(link)
    }
}
