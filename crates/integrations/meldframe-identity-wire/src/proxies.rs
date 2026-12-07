//! The reverse proxies whose `X-Forwarded-For` is believed (`MELDFRAME_TRUSTED_PROXIES`). The sign-in routes limit by
//! the address of the client, so which proxies the server believes is part of how sign-in is wired.

use std::net::IpAddr;

/// The variable that lists them.
pub const TRUSTED_PROXIES: &str = "MELDFRAME_TRUSTED_PROXIES";

/// The addresses of `spec`: comma-separated, blanks ignored; one that is not an address is an error that names the
/// variable and does not repeat the whole value, so a typo does not silently trust nothing.
pub fn trusted_proxies(spec: &str) -> Result<Vec<IpAddr>, String> {
    spec.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.parse()
                .map_err(|_| format!("{TRUSTED_PROXIES}: {s:?} is not an IP address"))
        })
        .collect()
}

/// The addresses of the process environment's `MELDFRAME_TRUSTED_PROXIES`: none when it is unset.
pub fn trusted_proxies_from_env() -> Result<Vec<IpAddr>, String> {
    match std::env::var(TRUSTED_PROXIES) {
        Ok(spec) => trusted_proxies(&spec),
        Err(std::env::VarError::NotPresent) => Ok(Vec::new()),
        Err(std::env::VarError::NotUnicode(_)) => {
            Err(format!("{TRUSTED_PROXIES} is not valid text"))
        }
    }
}
