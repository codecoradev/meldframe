//! Crates that only tests may depend on. The matrix lets a `bin` or a `tool` crate depend on a `tool` crate, so a
//! stand-in for a service (the fake identity provider, ADR-0022 slice 9) could be pulled into a product by one line of
//! a manifest, and its test keys and its loopback listener would ship. This check names such crates and allows them as
//! a dev-dependency only, which no release build links.

use std::fmt;

use crate::rules::Package;

/// The crates that are for tests and tools only: no crate may take one as a normal or a build dependency, and each
/// must stay of kind `tool`.
pub const TEST_ONLY: [&str; 1] = ["meldframe-fake-idp"];

/// A crate that depends on a test-only crate outside its dev-dependencies, or a test-only crate that is not a `tool`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Violation {
    pub krate: String,
    pub reason: String,
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.krate, self.reason)
    }
}

/// Every violation, sorted.
pub fn check(packages: &[Package]) -> Vec<Violation> {
    let mut out = Vec::new();
    for p in packages {
        if TEST_ONLY.contains(&p.name.as_str()) && p.kind.as_deref() != Some("tool") {
            out.push(Violation {
                krate: p.name.clone(),
                reason: "a test-only crate must stay of kind `tool`".into(),
            });
        }
        for name in TEST_ONLY {
            if p.dependencies.iter().any(|d| d == name) {
                out.push(Violation {
                    krate: p.name.clone(),
                    reason: format!(
                        "depends on `{name}`, which only tests may use (a dev-dependency is the one way; \
                         it holds test keys and a loopback listener that no product may link)"
                    ),
                });
            }
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkg(name: &str, kind: &str, deps: &[&str], dev: &[&str]) -> Package {
        Package {
            name: name.into(),
            kind: Some(kind.into()),
            dependencies: deps.iter().map(|d| (*d).into()).collect(),
            dev_dependencies: dev.iter().map(|d| (*d).into()).collect(),
            dir: format!("crates/{name}"),
            ..Package::default()
        }
    }

    const FAKE: &str = "meldframe-fake-idp";

    fn fake() -> Package {
        pkg(FAKE, "tool", &["meldframe-oidc"], &[])
    }

    #[test]
    fn a_dev_dependency_on_the_fake_passes() {
        let tests = pkg("meldframe-x-tests", "tool", &[], &[FAKE]);
        assert_eq!(check(&[fake(), tests]), vec![]);
    }

    #[test]
    fn a_normal_or_build_dependency_on_the_fake_fails_for_every_kind() {
        for kind in ["bin", "tool", "core", "integration", "app", "feature"] {
            let user = pkg("user", kind, &["serde", FAKE], &[]);
            let found = check(&[fake(), user]);
            assert_eq!(found.len(), 1, "{kind}");
            assert_eq!(found[0].krate, "user");
            assert!(found[0].reason.contains(FAKE), "{}", found[0].reason);
        }
    }

    #[test]
    fn a_crate_that_has_the_fake_both_ways_fails_once() {
        let user = pkg("user", "bin", &[FAKE], &[FAKE]);
        assert_eq!(check(&[fake(), user]).len(), 1);
    }

    #[test]
    fn the_fake_must_stay_a_tool() {
        for kind in ["bin", "core", "integration"] {
            let found = check(&[pkg(FAKE, kind, &[], &[])]);
            assert_eq!(found.len(), 1, "{kind}");
            assert_eq!(found[0].krate, FAKE);
        }
        let mut unlabelled = fake();
        unlabelled.kind = None;
        assert_eq!(check(&[unlabelled]).len(), 1, "no kind is not a tool");
    }

    #[test]
    fn a_crate_with_a_name_that_only_looks_like_the_fake_is_not_it() {
        let user = pkg(
            "user",
            "bin",
            &["meldframe-fake-idp-extra", "my-meldframe-fake-idp"],
            &[],
        );
        assert_eq!(check(&[user]), vec![]);
    }

    #[test]
    fn violations_come_sorted() {
        let b = pkg("b", "bin", &[FAKE], &[]);
        let a = pkg("a", "bin", &[FAKE], &[]);
        let names: Vec<_> = check(&[b, a]).into_iter().map(|v| v.krate).collect();
        assert_eq!(names, ["a", "b"]);
    }
}
