//! The browser leaves for the sign-in (wasm only): `AccessRequest::SignIn` is a navigation, not a request, because the provider's
//! page cannot be fetched and the cookie it ends with is set on the redirect back. The address and the page to come back to are
//! `meldframe_net_core::login_path`'s, which is tested natively; this file only reads where the page is and goes.

/// Go to the login route, to come back to this page (its path and query, never another origin's). A page with no `window` stays.
pub(crate) fn leave() {
    let Some(location) = web_sys::window().map(|w| w.location()) else {
        return;
    };
    let here = format!(
        "{}{}",
        location.pathname().unwrap_or_else(|_| "/".into()),
        location.search().unwrap_or_default()
    );
    let _ = location.assign(&meldframe_net_core::login_path(&here));
}
