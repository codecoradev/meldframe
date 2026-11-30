//! The source path in a panic report: it never names a directory that a person chose, and keeps the crate directory and
//! the path inside it only for a crate of this repository, by the shape of the repository.

use std::fs;
use std::path::Path;

use meldframe_flight::report::{Payload, PayloadClass};
use meldframe_flight::{BuildInfo, Flight, Location, MemStore, ReportKind, RunId, Scrubber, Store};

fn shown(path: &str) -> String {
    shown_with(path, &Scrubber::new())
}

fn shown_with(path: &str, scrubber: &Scrubber) -> String {
    let build = BuildInfo::new("1.2.3", "abcdef0123456789", "aarch64-macos");
    let mut f = Flight::start(
        MemStore::new(),
        RunId::from_start(1),
        build,
        scrubber.clone(),
        0,
    )
    .expect("start");
    let kind = ReportKind::Panic {
        payload: Payload::hidden(PayloadClass::Str, "x"),
        location: Some(Location {
            file: path.to_owned(),
            line: 1,
            column: 1,
        }),
        thread: None,
    };
    let name = f.report(1, &kind).expect("report").expect("written");
    let v: serde_json::Value =
        serde_json::from_slice(&f.store().read(f.run(), &name).expect("read")).expect("json");
    v["detail"]["location"]["file"]
        .as_str()
        .expect("file")
        .to_owned()
}

fn check(cases: &[(&str, &str)]) {
    for (path, want) in cases {
        assert_eq!(shown(path), *want, "{path}");
    }
}

#[test]
fn a_directory_that_only_looks_like_ours_is_not_kept() {
    check(&[
        (
            "/home/alice/work/meldframe-acme-client/src/main.rs",
            "src/main.rs",
        ),
        ("/Users/meldframe-alice/src/main.rs", "src/main.rs"),
        (
            "/home/alice/MeldFrame-Secret-Project/tests/a.rs",
            "tests/a.rs",
        ),
        (
            "C:\\Users\\alice\\meldframe-clientx\\src\\main.rs",
            "src/main.rs",
        ),
        (
            "/home/alice/.cargo/registry/src/index.crates.io-abc/meldframe-fake-1.0.0/src/lib.rs",
            "src/lib.rs",
        ),
        (
            "/home/alice/work/crates/meldframe-acme/src/lib.rs",
            "src/lib.rs",
        ),
        ("/home/alice/apps/acme-secret/src/main.rs", "src/main.rs"),
        (
            "/home/alice/crates/core/acme-secret/src/lib.rs",
            "src/lib.rs",
        ),
        (
            "/home/alice/frontends/acme/apps/secret/src/main.rs",
            "src/main.rs",
        ),
        (
            "/home/alice/crates/secret/meldframe-acme/src/lib.rs",
            "src/lib.rs",
        ),
        (
            "/home/alice/crates/core/meldframe-Secret/src/lib.rs",
            "src/lib.rs",
        ),
        (
            "/home/alice/crates/features/Secret Group/export/src/lib.rs",
            "src/lib.rs",
        ),
        (
            "/home/alice/frontends/rune/apps/Secret/src/main.rs",
            "src/main.rs",
        ),
    ]);
}

#[test]
fn the_crate_directory_is_the_one_nearest_the_file() {
    check(&[(
        "/home/alice/crates/core/meldframe-secret/src/crates/core/meldframe-flight/src/lib.rs",
        "meldframe-flight/src/lib.rs",
    )]);
}

#[test]
fn a_name_or_a_segment_longer_than_64_bytes_is_not_kept() {
    let long = "a".repeat(65); // a name of exactly 64 bytes is kept below
    check(&[
        (
            &format!("crates/core/meldframe-{}/src/lib.rs", "a".repeat(54)),
            &format!("meldframe-{}/src/lib.rs", "a".repeat(54)),
        ),
        (
            &format!("/h/crates/core/meldframe-{long}/src/lib.rs"),
            "src/lib.rs",
        ),
        (
            &format!("crates/core/meldframe-flight/src/{long}/x.rs"),
            "x.rs",
        ),
    ]);
}

#[test]
fn a_crate_of_this_repository_keeps_its_directory_and_the_path_inside_it() {
    check(&[
        (
            "crates/core/meldframe-flight/src/lib.rs",
            "meldframe-flight/src/lib.rs",
        ),
        (
            "crates/core/meldframe-flight/src/foo/mod.rs",
            "meldframe-flight/src/foo/mod.rs",
        ),
        (
            "/home/alice/rune/crates/app/meldframe-app/src/bin/sub/x.rs",
            "meldframe-app/src/bin/sub/x.rs",
        ),
        (
            "C:\\Users\\bob\\meldframe\\crates\\integrations\\meldframe-http\\src\\routes\\files.rs",
            "meldframe-http/src/routes/files.rs",
        ),
        (
            "crates/core/meldframe-flight/tests/report.rs",
            "meldframe-flight/tests/report.rs",
        ),
        (
            "crates/core/meldframe-flight/build.rs",
            "meldframe-flight/build.rs",
        ),
        (
            "crates/features/export/export/src/html/css.rs",
            "export/src/html/css.rs",
        ),
        ("apps/server/src/main.rs", "server/src/main.rs"),
        ("apps/web/rust/main.rs", "main.rs"),
        (
            "/home/alice/meldframe/apps/server/src/routes/mod.rs",
            "server/src/routes/mod.rs",
        ),
        (
            "frontends/rune/crates/ui/meldframe-ui-rune/src/a/b.rs",
            "meldframe-ui-rune/src/a/b.rs",
        ),
        (
            "frontends/rune/crates/features/canvas-ui-rune/src/lib.rs",
            "canvas-ui-rune/src/lib.rs",
        ),
        (
            "frontends/rune/crates/rune-pin/src/lib.rs",
            "rune-pin/src/lib.rs",
        ),
        (
            "/home/alice/m/frontends/rune/apps/desktop/src/main.rs",
            "desktop/src/main.rs",
        ),
        ("frontends/rune/tools/snap/src/main.rs", "snap/src/main.rs"),
    ]);
}

#[test]
fn inside_our_crate_only_a_plain_path_under_a_source_directory_is_kept() {
    check(&[
        ("crates/core/meldframe-flight/fixtures/Q3 plan/x.rs", "x.rs"),
        ("crates/core/meldframe-flight/src/Q3 plan/x.rs", "x.rs"),
        ("crates/core/meldframe-flight/src/Q3\u{202e}/x.rs", "x.rs"),
        ("crates/core/meldframe-flight/src/../x.rs", "x.rs"),
        ("crates/core/meldframe-flight/Q3 plan.rs", "Q3 plan.rs"),
    ]);
}

#[test]
fn a_source_directory_outside_our_crates_keeps_only_itself() {
    check(&[
        ("/home/alice/proj/benches/b.rs", "benches/b.rs"),
        ("/home/alice/proj/examples/e.rs", "examples/e.rs"),
        ("/home/alice/proj/src/bin/tool.rs", "bin/tool.rs"),
        ("/home/alice/proj/tests/t.rs", "tests/t.rs"),
        ("/home/alice/proj/docs/d.rs", "d.rs"),
        ("/home/alice/proj/src/deep/er/mod.rs", "mod.rs"),
        ("", ""),
        ("/", ""),
    ]);
}

#[test]
fn the_shown_path_is_scrubbed_and_made_safe() {
    let token = "mf_dev_0123456789abcdef0123456789abcdef";
    let path = format!("/home/alice/proj/src/{token}.rs");
    let out = shown(&path);
    assert!(!out.contains("0123456789abcdef"), "{out}");
    let mut scrubber = Scrubber::new();
    scrubber.add_literal("acme_secret");
    let out = shown_with("crates/core/meldframe-flight/src/acme_secret.rs", &scrubber);
    assert!(!out.contains("acme_secret"), "{out}");
    let out = shown("/home/alice/proj/src/a\u{202e}b\u{200b}.rs");
    assert_eq!(out, "src/ab.rs");
    let long = format!("/home/alice/proj/src/{}.rs", "a".repeat(500));
    assert!(shown(&long).chars().count() <= 120);
}

/// Every crate directory of this workspace keeps its name, so a crate added with a name the rule does not know shows
/// here and is not silently cut to its file name in reports.
#[test]
fn every_crate_directory_of_the_workspace_keeps_its_name() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut dirs: Vec<String> = Vec::new();
    for pattern in [
        "crates/*/*",
        "crates/features/*/*",
        "apps/*",
        "frontends/rune/crates/*/*",
        "frontends/rune/crates/*",
        "frontends/rune/apps/*",
        "frontends/rune/tools/*",
    ] {
        dirs.extend(manifest_dirs(&root, pattern));
    }
    assert!(dirs.len() > 40, "{} crate directories found", dirs.len());
    assert!(dirs.contains(&"crates/core/meldframe-flight".to_owned()));
    for dir in dirs {
        let name = dir.rsplit('/').next().expect("name");
        assert_eq!(
            shown(&format!("{dir}/src/x/y.rs")),
            format!("{name}/src/x/y.rs"),
            "{dir}"
        );
    }
}

/// The directories matching `pattern` (`*` is one directory) that hold a `Cargo.toml`, relative to `root`.
fn manifest_dirs(root: &Path, pattern: &str) -> Vec<String> {
    let mut found = vec![String::new()];
    for part in pattern.split('/') {
        let mut next = Vec::new();
        for base in &found {
            let at = |p: &str| {
                if base.is_empty() {
                    p.to_owned()
                } else {
                    format!("{base}/{p}")
                }
            };
            if part == "*" {
                let Ok(entries) = fs::read_dir(root.join(base)) else {
                    continue;
                };
                for e in entries.flatten() {
                    if e.path().is_dir() {
                        next.push(at(&e.file_name().to_string_lossy()));
                    }
                }
            } else if root.join(at(part)).is_dir() {
                next.push(at(part));
            }
        }
        found = next;
    }
    found.retain(|d| root.join(d).join("Cargo.toml").is_file());
    found.sort();
    found
}
