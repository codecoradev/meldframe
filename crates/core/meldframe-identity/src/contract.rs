//! The cases every adapter of `IdentityStore` passes, and `store_contract!` that runs them as tests.
//!
//! An adapter's test file calls [`store_contract!`](crate::store_contract) with a function that returns a fresh,
//! empty store, or `None` when its backend is not available (a Postgres adapter without `DATABASE_URL`): the cases
//! then skip, loudly, unless `MELDFRAME_REQUIRE_PG` is set, which makes a missing backend a failure (CI sets it).
//! Each case gets its own store.

use crate::{
    IdentityError, IdentityStore, NewIds, PersonId, Role, SignIn, SignupPolicy, Subject,
    WorkspaceId,
};

const ISSUER: &str = "https://id.example/";

fn subject(sub: &str) -> Subject {
    Subject::new(ISSUER, sub).expect("a plain subject")
}

/// Ids made from one byte, so two numbers give two different people and workspaces.
fn ids(n: u8) -> NewIds {
    NewIds::from_entropy(&[n; 26])
}

fn sign_in(sub: &str, n: u8, policy: SignupPolicy) -> SignIn {
    SignIn::new(subject(sub), "Ada", ids(n), policy)
}

fn listed(store: &mut impl IdentityStore, sub: &str) {
    store.allow_subject(&subject(sub)).expect("allow");
}

/// A subject that is not listed is refused, and nothing is created: no person, no workspace.
pub fn an_unlisted_subject_is_refused_and_nothing_is_created(store: &mut impl IdentityStore) {
    let refused = store.sign_in(sign_in("nobody", 1, SignupPolicy::Allowlist));
    assert_eq!(refused, Err(IdentityError::SignupClosed));
    assert_eq!(store.person_by_subject(&subject("nobody")), Ok(None));
    assert_eq!(store.person(&ids(1).person), Ok(None));
    assert_eq!(store.workspace(&ids(1).workspace), Ok(None));
    assert_eq!(store.is_allowed(&subject("nobody")), Ok(false));
}

/// The first sign-in of a listed subject creates the person, one personal workspace that the person owns, and the
/// owner membership, and reads back through every lookup.
pub fn a_listed_subject_signs_in_and_gets_a_person_and_one_personal_workspace(
    store: &mut impl IdentityStore,
) {
    listed(store, "ada");
    let first = store
        .sign_in(sign_in("ada", 1, SignupPolicy::Allowlist))
        .unwrap();
    assert!(first.created);
    assert_eq!(first.person.id, ids(1).person);
    assert_eq!(first.workspace, ids(1).workspace);
    assert_eq!(first.person.display_name, "Ada");
    assert_eq!(first.person.subject, subject("ada"));
    assert!(!first.person.is_disabled());
    assert_eq!(
        store.person(&first.person.id),
        Ok(Some(first.person.clone()))
    );
    assert_eq!(
        store.person_by_subject(&subject("ada")),
        Ok(Some(first.person.clone()))
    );
    let workspace = store
        .workspace(&first.workspace)
        .unwrap()
        .expect("the workspace");
    assert_eq!(workspace.owner, first.person.id);
    let memberships = store.memberships_of(&first.person.id).unwrap();
    assert_eq!(memberships.len(), 1);
    assert_eq!(memberships[0].workspace, first.workspace);
    assert_eq!(memberships[0].person, first.person.id);
    assert_eq!(memberships[0].role, Role::Owner);
    // The actor of the person is derived from the id and never from the subject.
    assert_eq!(
        first.person.id.actor(),
        format!("person:{}", ids(1).person.as_str())
    );
}

/// A second sign-in of the same subject finds the same person and workspace, creates nothing, and does not use the
/// new ids it was given.
pub fn a_second_sign_in_finds_the_same_person_and_workspace_and_creates_nothing(
    store: &mut impl IdentityStore,
) {
    listed(store, "ada");
    let first = store
        .sign_in(sign_in("ada", 1, SignupPolicy::Allowlist))
        .unwrap();
    let again = store
        .sign_in(sign_in("ada", 2, SignupPolicy::Allowlist))
        .unwrap();
    assert!(!again.created);
    assert_eq!(again.person, first.person);
    assert_eq!(again.workspace, first.workspace);
    assert_eq!(store.person(&ids(2).person), Ok(None));
    assert_eq!(store.workspace(&ids(2).workspace), Ok(None));
    assert_eq!(store.memberships_of(&first.person.id).unwrap().len(), 1);
}

/// The identity is the issuer and the subject together: the same subject at another issuer is another person.
pub fn the_same_subject_at_another_issuer_is_another_person(store: &mut impl IdentityStore) {
    let other = Subject::new("https://other.example/", "ada").unwrap();
    store.allow_subject(&subject("ada")).unwrap();
    store.allow_subject(&other).unwrap();
    let a = store
        .sign_in(sign_in("ada", 1, SignupPolicy::Allowlist))
        .unwrap();
    let b = store
        .sign_in(SignIn::new(other, "Ada", ids(2), SignupPolicy::Allowlist))
        .unwrap();
    assert!(a.created && b.created);
    assert_ne!(a.person.id, b.person.id);
    // Listing one issuer's subject says nothing of the other's.
    let third = Subject::new("https://third.example/", "ada").unwrap();
    assert_eq!(store.is_allowed(&third), Ok(false));
}

/// Allowing a subject twice is one entry, and the allow-list answers per subject.
pub fn allowing_a_subject_twice_is_one_entry(store: &mut impl IdentityStore) {
    assert_eq!(store.is_allowed(&subject("ada")), Ok(false));
    listed(store, "ada");
    listed(store, "ada");
    assert_eq!(store.is_allowed(&subject("ada")), Ok(true));
    assert_eq!(store.is_allowed(&subject("bob")), Ok(false));
}

/// The allow-list is a rule of sign-up: a person who exists signs in again whatever the policy says.
pub fn an_existing_person_signs_in_again_whatever_the_policy_says(store: &mut impl IdentityStore) {
    let open = SignupPolicy::Open { max_people: 5 };
    let first = store.sign_in(sign_in("ada", 1, open)).unwrap();
    let again = store
        .sign_in(sign_in("ada", 2, SignupPolicy::Allowlist))
        .unwrap();
    assert_eq!(again.person.id, first.person.id);
    assert!(!again.created);
}

/// Open sign-up admits anyone up to the cap of people; a person who exists still signs in at the cap.
pub fn open_signup_admits_anyone_up_to_the_cap(store: &mut impl IdentityStore) {
    let open = SignupPolicy::Open { max_people: 2 };
    assert!(store.sign_in(sign_in("a", 1, open)).unwrap().created);
    assert!(store.sign_in(sign_in("b", 2, open)).unwrap().created);
    assert_eq!(
        store.sign_in(sign_in("c", 3, open)),
        Err(IdentityError::PeopleFull)
    );
    assert_eq!(store.person_by_subject(&subject("c")), Ok(None));
    assert_eq!(store.workspace(&ids(3).workspace), Ok(None));
    assert!(!store.sign_in(sign_in("a", 4, open)).unwrap().created);
}

/// Two people have two workspaces; neither is a member of the other's.
pub fn two_people_do_not_share_a_workspace(store: &mut impl IdentityStore) {
    let open = SignupPolicy::Open { max_people: 5 };
    let a = store.sign_in(sign_in("a", 1, open)).unwrap();
    let b = store.sign_in(sign_in("b", 2, open)).unwrap();
    assert_ne!(a.workspace, b.workspace);
    let of = |store: &mut dyn IdentityStore, p: &PersonId| -> Vec<WorkspaceId> {
        store
            .memberships_of(p)
            .unwrap()
            .into_iter()
            .map(|m| m.workspace)
            .collect()
    };
    assert_eq!(of(store, &a.person.id), vec![a.workspace.clone()]);
    assert_eq!(of(store, &b.person.id), vec![b.workspace]);
    assert_eq!(
        store.workspace(&a.workspace).unwrap().unwrap().owner,
        a.person.id
    );
}

/// Ids that are already taken are refused as `IdTaken` and the second subject is not created, so a caller that
/// reuses ids cannot overwrite a person or a workspace.
pub fn ids_that_are_taken_are_refused_and_nothing_is_overwritten(store: &mut impl IdentityStore) {
    let open = SignupPolicy::Open { max_people: 5 };
    let a = store.sign_in(sign_in("a", 1, open)).unwrap();
    assert_eq!(
        store.sign_in(sign_in("b", 1, open)),
        Err(IdentityError::IdTaken)
    );
    assert_eq!(store.person_by_subject(&subject("b")), Ok(None));
    assert_eq!(
        store.person(&a.person.id).unwrap().unwrap().subject,
        subject("a")
    );
    // A new person with the old person's id and a new workspace id is refused too, and so is the other way round.
    let mixed = NewIds {
        person: ids(1).person,
        workspace: ids(9).workspace,
    };
    assert_eq!(
        store.sign_in(SignIn::new(subject("c"), "C", mixed, open)),
        Err(IdentityError::IdTaken)
    );
    assert_eq!(store.workspace(&ids(9).workspace), Ok(None));
    let mixed = NewIds {
        person: ids(8).person,
        workspace: ids(1).workspace,
    };
    assert_eq!(
        store.sign_in(SignIn::new(subject("d"), "D", mixed, open)),
        Err(IdentityError::IdTaken)
    );
    assert_eq!(store.person(&ids(8).person), Ok(None));
}

/// The display name is made safe and capped where it enters, and is never empty.
pub fn the_display_name_is_made_safe_capped_and_never_empty(store: &mut impl IdentityStore) {
    let open = SignupPolicy::Open { max_people: 5 };
    let name = |store: &mut dyn IdentityStore, sub: &str, n: u8, raw: &str| {
        let claim = SignIn::new(subject(sub), raw, ids(n), open);
        store.sign_in(claim).unwrap().person.display_name
    };
    assert_eq!(name(store, "a", 1, "A\u{202e}d\u{200b}a"), "Ada");
    assert_eq!(
        name(store, "b", 2, &"x".repeat(1_000)).chars().count(),
        crate::MAX_DISPLAY_NAME
    );
    let blank = name(store, "c", 3, " \u{200b} ");
    assert_eq!(blank, format!("Person {}", &ids(3).person.as_str()[4..8]));
}

/// Disabling a person marks it with the time of the first call, a second call changes nothing, the person can no
/// longer sign in, and the rows stay (a tombstone-ready id, a workspace that is still there).
pub fn a_disabled_person_cannot_sign_in_and_disabling_twice_keeps_the_first_time(
    store: &mut impl IdentityStore,
) {
    let open = SignupPolicy::Open { max_people: 5 };
    let a = store.sign_in(sign_in("a", 1, open)).unwrap();
    assert_eq!(store.disable(&a.person.id, 1_000), Ok(()));
    assert_eq!(store.disable(&a.person.id, 2_000), Ok(()));
    let person = store.person(&a.person.id).unwrap().unwrap();
    assert!(person.is_disabled());
    assert_eq!(person.disabled_at_ms, Some(1_000));
    // A time of 0 is a time, not the mark of a person who is not disabled.
    let z = store.sign_in(sign_in("z", 9, open)).unwrap();
    assert_eq!(store.disable(&z.person.id, 0), Ok(()));
    let person = store.person(&z.person.id).unwrap().unwrap();
    assert!(person.is_disabled());
    assert_eq!(person.disabled_at_ms, Some(0));
    assert_eq!(
        store.sign_in(sign_in("a", 2, open)),
        Err(IdentityError::Disabled)
    );
    assert!(store.workspace(&a.workspace).unwrap().is_some());
    // Another person is not touched.
    assert!(store.sign_in(sign_in("b", 3, open)).unwrap().created);
    assert!(!store.person(&ids(3).person).unwrap().unwrap().is_disabled());
}

/// Disabling a person that does not exist is refused.
pub fn disabling_an_unknown_person_is_refused(store: &mut impl IdentityStore) {
    assert_eq!(
        store.disable(&ids(1).person, 1),
        Err(IdentityError::UnknownPerson)
    );
}

/// Generate one `#[test]` per contract case, each against a store from `$make` (`fn() -> Option<impl IdentityStore>`).
/// A test file that runs under WASM needs `use wasm_bindgen_test::wasm_bindgen_test as test;` on `wasm32` first.
#[macro_export]
macro_rules! store_contract {
    ($make:path) => {
        $crate::store_contract!(@each $make,
            an_unlisted_subject_is_refused_and_nothing_is_created,
            a_listed_subject_signs_in_and_gets_a_person_and_one_personal_workspace,
            a_second_sign_in_finds_the_same_person_and_workspace_and_creates_nothing,
            the_same_subject_at_another_issuer_is_another_person,
            allowing_a_subject_twice_is_one_entry,
            an_existing_person_signs_in_again_whatever_the_policy_says,
            open_signup_admits_anyone_up_to_the_cap,
            two_people_do_not_share_a_workspace,
            ids_that_are_taken_are_refused_and_nothing_is_overwritten,
            the_display_name_is_made_safe_capped_and_never_empty,
            a_disabled_person_cannot_sign_in_and_disabling_twice_keeps_the_first_time,
            disabling_an_unknown_person_is_refused
        );
    };
    (@each $make:path, $($case:ident),+) => {
        $(
            #[test]
            fn $case() {
                match $make() {
                    Some(mut store) => $crate::contract::$case(&mut store),
                    None if ::std::env::var_os("MELDFRAME_REQUIRE_PG").is_some() => {
                        panic!("MELDFRAME_REQUIRE_PG is set but the identity backend is not available")
                    }
                    None => eprintln!("SKIPPED {}: the identity backend is not available", stringify!($case)),
                }
            }
        )+
    };
}
