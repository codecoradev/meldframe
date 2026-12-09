//! What the page's address says about the polling fallback of the live connection.
//!
//! The query word is `?poll=` (E8.4.2, box 1). The default is the fallback as the half has it, on after three socket attempts in a row
//! failed; `?poll=off` keeps the socket only (what the page did before the fallback), and `?poll=only` polls from the first subscribe
//! with no socket (a check for a network that refuses the upgrade; nobody needs it otherwise). Any other value is the default, so a page
//! that is linked with a word of a later build still works.

#[cfg(any(target_arch = "wasm32", test))]
use meldframe_net_web::Fallback;

/// The fallback a query string (`location.search`) asks for.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn fallback_of(query: &str) -> Fallback {
    let word = query
        .trim_start_matches('?')
        .split('&')
        .find_map(|pair| pair.strip_prefix("poll="));
    match word {
        Some("off") => Fallback::OFF,
        Some("only") => Fallback::FROM_THE_START,
        _ => Fallback::AFTER_THREE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fallback_is_on_after_three_failures_unless_the_query_says_otherwise() {
        assert_eq!(fallback_of(""), Fallback::AFTER_THREE);
        assert_eq!(fallback_of("?live=1"), Fallback::AFTER_THREE);
        assert_eq!(fallback_of("?live=1&poll=off"), Fallback::OFF);
        assert_eq!(fallback_of("?poll=only&live=1"), Fallback::FROM_THE_START);
        assert_eq!(fallback_of("?poll=sometimes"), Fallback::AFTER_THREE);
        assert_eq!(fallback_of("?xpoll=off"), Fallback::AFTER_THREE);
    }
}
