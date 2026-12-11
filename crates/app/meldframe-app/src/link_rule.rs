//! The app's link rule: whether a link may be opened, decided from where its text came from and from what it says.
//!
//! (E8.4.2, box 2: external links go through the app's link rule, and never from text that came from a model.) A front end asks
//! before it moves the page or opens a tab, and only when a person activated the link. The rule is a function of three texts, so
//! nothing is fetched and nothing opens by itself. How a link is read is `meldframe-text`'s ([`check_text`], [`same_origin`],
//! [`check_url`]), which the browser's bridge shares for its second look.

use meldframe_text::{LinkRefused, check_text, check_url, same_origin};

/// Where the text of a link came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkSource {
    /// Text that came from a model: the text or the name of a node, an agent's note, anything a server or a file passed on from
    /// one. It is shown as text and never opened, whatever it says, so a model cannot send the person somewhere by writing an
    /// address.
    Model,
    /// A link of the program's own or one a person wrote: a navigation of the page to its own origin (a route, a file, a
    /// fragment), or an address a person entered.
    Person,
}

/// How a link that may be opened is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    /// In this page: the link is of the page's own origin.
    Navigate,
    /// In another tab, with no way back to this page and no word of where the person came from: the link is of another origin.
    NewTab,
}

/// Why a link was not opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The text came from a model ([`LinkSource::Model`]).
    FromModel,
    /// The address is not a link that may be opened: empty, not a link of a kind the app opens, or one the link rule of
    /// `meldframe-text` refuses (another scheme than https, a name in front of the host, an address or a name set aside for local
    /// use, a character that hides, too long).
    Address(LinkRefused),
}

/// Whether `link`, whose text came from `source`, may be opened on the page of `origin`, and how; or why not.
///
/// A link from text that came from a model is never opened. Any other link is read first as text ([`check_text`]: not empty, not
/// long, printable ASCII), and is then of the page's own origin or of another. Of the page's own ([`same_origin`]: an address on
/// the origin, or a reference with no scheme) it is gone to in the page ([`Opening::Navigate`]). Of another origin it opens in
/// another tab ([`Opening::NewTab`]), and only when its address is one that may be opened there ([`check_url`]).
///
/// `origin` is the page's origin as a browser serializes it (`location.origin`; `null` or empty for a page that has none, where a
/// reference with no scheme is no link). A front end that is given [`Opening::Navigate`] goes to the link in the page itself, in
/// the call the person's activation came in; it opens nothing for a refusal.
pub fn may_open(link: &str, origin: &str, source: LinkSource) -> Result<Opening, Refusal> {
    if source == LinkSource::Model {
        return Err(Refusal::FromModel);
    }
    check_text(link).map_err(Refusal::Address)?;
    if same_origin(link, origin) {
        return Ok(Opening::Navigate);
    }
    check_url(link).map_err(Refusal::Address)?;
    Ok(Opening::NewTab)
}
