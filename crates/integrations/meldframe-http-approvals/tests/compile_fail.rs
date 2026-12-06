//! Compile-fail proof that the seam of the routes takes a person and nothing else (ADR-0022, slice 17): `Approver::decide`
//! takes a `PersonRef`, so code that holds only a `Principal` (an agent's, or any other) cannot call it. The case under
//! `tests/ui` is pinned to the exact compiler output in its `.stderr` file, which names the error code, so it cannot pass
//! by failing for another reason; `pass_decide.rs` is the companion that compiles.
//!
//! The `.stderr` file depends on the compiler version; `rust-toolchain.toml` pins it. After a toolchain bump, or a change
//! to the signature of `Approver::decide` (the output quotes it), regenerate it with
//! `TRYBUILD=overwrite cargo test -p meldframe-http-approvals --test compile_fail` and review the diff.

#[test]
fn only_a_person_ref_reaches_the_approver() {
    let t = trybuild::TestCases::new();
    t.pass("tests/ui/pass_decide.rs");
    t.compile_fail("tests/ui/decide_with_principal.rs");
}
