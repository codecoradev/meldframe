//! The Postgres adapter passes the same identity contract as the memory adapter, unchanged: the 85 cases of
//! `store_contract!`, each on a schema of its own.

mod pg_common;

fn make() -> Option<pg_common::Scratch> {
    pg_common::fresh()
}

meldframe_identity::store_contract!(make);
