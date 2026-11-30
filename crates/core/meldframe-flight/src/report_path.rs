//! The source path of a panic, cut to what cannot name a person.
//!
//! The standard library gives the path the compiler was given: relative to the workspace for a crate of ours
//! (`crates/core/meldframe-flight/src/lib.rs`), but absolute for a dependency and for a build run from another
//! directory (`/home/alice/.cargo/registry/src/.../serde-1.0/src/de/mod.rs`), and such a path holds a home directory.
//! A directory name proves nothing (`meldframe-acme-client` can be a person's own project), so a crate directory is kept
//! only when its place has the shape this repository gives its crates:
//!
//! - `crates/<kind>/meldframe-<name>` with `<kind>` one of `app`, `core`, `engines`, `integrations`, `os` and `ui`;
//! - `crates/features/<group>/<name>`;
//! - `apps/server` and `apps/web`;
//! - in the Rune workspace, `frontends/rune/crates/<core|features|os|ui>/<name>`, `frontends/rune/crates/rune-pin`,
//!   `frontends/rune/apps/<name>` and `frontends/rune/tools/<name>`.
//!
//! Names are lower case letters, digits and `-`, and the shape is read from the right, so it may follow any directory
//! (a clone in a home directory). Where it holds, the path is kept from the crate directory to the file when every
//! segment inside is plain (`A-Za-z0-9._-`, not `..`) and the first is `src`, `tests`, `benches`, `examples` or `bin`
//! (or the file is in the crate directory, as `build.rs` is): `meldframe-flight/src/foo/mod.rs`. That is inside our
//! crate, so it carries no home directory. Anywhere else the report keeps the file name, and the directory it is in
//! when that is `src`, `tests`, `benches`, `examples` or `bin` (`src/lib.rs`): the directories above are dropped
//! because a person chose them. Both `/` and `\` separate segments. A fork that adds a crate in another place gets
//! the file name only, which is the safe side; the test `every_crate_directory_of_the_workspace_keeps_its_name` fails
//! when a crate of this repository is not kept.

use crate::limits::MAX_TEXT;
use crate::record::safe_text;
use crate::scrub::Scrubber;

/// The directories a source file is kept under.
const SOURCE_DIRS: [&str; 5] = ["src", "tests", "benches", "examples", "bin"];
/// The kinds of the crates under `crates/` whose directories start with `meldframe-`.
const KINDS: [&str; 6] = ["app", "core", "engines", "integrations", "os", "ui"];
/// The kinds under `frontends/rune/crates/`.
const RUNE_KINDS: [&str; 4] = ["core", "features", "os", "ui"];
/// The longest segment of a name or a path inside a crate.
const MAX_SEGMENT: usize = 64;

/// `path` as a report shows it, made safe and scrubbed.
pub(crate) fn short_path(path: &str, scrubber: &Scrubber) -> String {
    let segments: Vec<&str> = path.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
    safe_text(&kept(&segments).join("/"), scrubber, MAX_TEXT)
}

fn kept<'a>(segments: &[&'a str]) -> Vec<&'a str> {
    // Our own crate, from the right: the crate directory is followed by at least the file.
    for i in (0..segments.len().saturating_sub(1)).rev() {
        let inside = &segments[i + 1..];
        let source = inside.len() == 1 || SOURCE_DIRS.contains(&inside[0]);
        if source && inside.iter().all(|s| plain(s)) && is_crate_dir(&segments[..i], segments[i]) {
            return segments[i..].to_vec();
        }
    }
    let mut kept: Vec<&str> = segments.last().copied().into_iter().collect();
    if let Some(dir) = segments.len().checked_sub(2).map(|n| segments[n])
        && SOURCE_DIRS.contains(&dir)
    {
        kept.insert(0, dir);
    }
    kept
}

/// True when `name`, in the directory `before`, is the directory of a crate of this repository (see the module).
fn is_crate_dir(before: &[&str], name: &str) -> bool {
    // `crates/features/<group>/<name>` also fits `<crate>/src` of a crate that is one level up.
    if SOURCE_DIRS.contains(&name) {
        return false;
    }
    let ends = |tail: &[&str]| before.ends_with(tail);
    let last = before.last().copied().unwrap_or("");
    let ours = ends(&["crates", last]) && KINDS.contains(&last) && name.starts_with("meldframe-");
    let feature = ends(&["crates", "features", last]) && lower_name(last);
    let rune_crate = ends(&["frontends", "rune", "crates", last]) && RUNE_KINDS.contains(&last);
    let rune_other = ends(&["frontends", "rune", "apps"]) || ends(&["frontends", "rune", "tools"]);
    ((ours || feature || rune_crate || rune_other) && lower_name(name))
        || (ends(&["apps"]) && matches!(name, "server" | "web"))
        || (ends(&["frontends", "rune", "crates"]) && name == "rune-pin")
}

/// Lower case letters, digits and `-`, at most [`MAX_SEGMENT`] bytes.
fn lower_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_SEGMENT
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `A-Za-z0-9._-` and not made of dots alone, at most [`MAX_SEGMENT`] bytes: a path segment of a source tree.
fn plain(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_SEGMENT
        && s.bytes().any(|b| b != b'.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}
