//! The plain data of the access screens of the app layer: the vocabulary (`vocab`: a tier, the session, a grant's status and
//! buttons, the answer to an approval) and the steps, requests and answers of the screens (`ops`), ADR-0022 slice 18. A leaf of
//! `meldframe-app-model`, which re-exports it and holds the rows and the state that name an actor, split off to keep that crate
//! under the monolith threshold. Data only; the rules are `meldframe-app-access`.

pub mod ops;
pub mod vocab;
