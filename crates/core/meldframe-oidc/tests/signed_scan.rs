//! A source scan (ADR-0022, slice 5b): `Signed` is the proof that a signature was checked. Outside the crate its fields
//! and constructor are private; inside it `Signed::new` is `pub(crate)`, so the rule that only `verify.rs` makes one is
//! held here, by reading the sources. Native only: a WASM test has no file system.
#![cfg(not(target_arch = "wasm32"))]

use std::fs;
use std::path::Path;

/// Every line of code (a comment is not code) of every file under `src/` that calls `Signed::new(`, as `file:line`.
fn calls() -> (usize, Vec<String>) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = 0;
    let mut found = Vec::new();
    for entry in fs::read_dir(&dir).expect("the sources") {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        files += 1;
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        for (i, line) in fs::read_to_string(&path).unwrap().lines().enumerate() {
            let code = line.trim_start();
            if !code.starts_with("//") && code.contains("Signed::new(") {
                found.push(format!("{name}:{}", i + 1));
            }
        }
    }
    (files, found)
}

#[test]
fn only_verify_rs_makes_a_signed() {
    let (files, found) = calls();
    assert!(
        files >= 10,
        "the scan read {files} files: is the path right?"
    );
    assert!(
        !found.is_empty(),
        "the scan found no call at all, so it proves nothing"
    );
    let others: Vec<_> = found
        .iter()
        .filter(|f| !f.starts_with("verify.rs:"))
        .collect();
    assert!(
        others.is_empty(),
        "Signed::new outside verify.rs: {others:?}"
    );
    assert_eq!(
        found.len(),
        1,
        "verify_signature is the one place: {found:?}"
    );
}
