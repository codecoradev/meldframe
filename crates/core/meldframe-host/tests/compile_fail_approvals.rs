//! Compile-fail proof that only a person can answer an approval (ADR-0022, slice 17): `Approvals::answer` takes a
//! `PersonRef`, which `Principal::as_person` makes for a person and for no one else. Each case under `tests/ui` is pinned
//! to the exact compiler output in its `.stderr` file, which names the error code, so a case cannot pass by failing for
//! another reason; `pass_answer.rs` is the companion that compiles. The private field of `PersonRef` is not compile-tested
//! here (`meldframe-principal` has the case of a plain `Principal`).
//!
//! The `.stderr` files depend on the compiler version; `rust-toolchain.toml` pins it. After a toolchain bump, or a change
//! to the signature of `Approvals::answer` (the output quotes it), regenerate them with
//! `TRYBUILD=overwrite cargo test -p meldframe-host --test compile_fail_approvals` and review the diff.

#[test]
fn only_a_person_ref_answers_an_approval() {
    let t = trybuild::TestCases::new();
    t.pass("tests/ui/pass_answer.rs");
    t.compile_fail("tests/ui/answer_with_principal.rs");
    t.compile_fail("tests/ui/answer_with_option.rs");
}
