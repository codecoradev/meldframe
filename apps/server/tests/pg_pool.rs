//! The size of the Postgres pool is the caller's choice (`MELDFRAME_DB_POOL`), 8 when nobody chooses, and a store on
//! the smallest pool still works.

#[path = "rooms_common/mod.rs"]
mod common;

use meldframe_host::{Gate, Op, Principal, Room};
use meldframe_protocol::Command;
use meldframe_server::{DEFAULT_POOL_SIZE, PgStore};

#[test]
fn a_pool_of_no_connection_is_refused_before_any_connection_is_made() {
    // The address is never dialled: the size is checked first, so this needs no database.
    let e = PgStore::connect_sized("postgres://nobody@127.0.0.1:1/none", 0).unwrap_err();
    assert!(e.to_string().contains("at least 1"), "{e}");
}

#[test]
fn the_default_pool_is_8_and_a_sized_one_is_what_was_asked() {
    let Some(url) = common::database_url() else {
        eprintln!("SKIPPED: DATABASE_URL is not set");
        return;
    };
    assert_eq!(DEFAULT_POOL_SIZE, 8);
    let default = common::Scratch::new(&url);
    assert_eq!(default.store().pool_size(), 8);
    let schema = common::unique_schema();
    let sized = PgStore::connect_in_schema_sized(&url, &schema, 3).unwrap();
    assert_eq!(sized.pool_size(), 3);
    drop(sized);
    PgStore::drop_schema(&url, &schema).unwrap();
}

#[test]
fn a_pool_of_one_connection_still_writes_and_restores() {
    let Some(url) = common::database_url() else {
        eprintln!("SKIPPED: DATABASE_URL is not set");
        return;
    };
    let schema = common::unique_schema();
    let one = PgStore::connect_in_schema_sized(&url, &schema, 1).unwrap();
    let who = Principal::new("ws_1", "a");
    let mut room = Room::open("ws_1", "file_a", one.clone()).unwrap();
    for i in 0..3 {
        let node = serde_json::from_value(
            serde_json::json!({"id": format!("n{i}"), "type": "frame", "parentId": null}),
        )
        .unwrap();
        let add = Command::AddNode { node, index: None };
        let adm = Gate::new()
            .submit(&who, vec![Op::new(format!("k{i}"), add)])
            .unwrap()
            .admitted
            .remove(0);
        room.accept(adm).unwrap();
    }
    assert_eq!(room.seq(), 3);
    let again = Room::open("ws_1", "file_a", one.clone()).unwrap();
    assert_eq!(again.seq(), 3);
    drop((room, again, one));
    PgStore::drop_schema(&url, &schema).unwrap();
}

#[test]
fn a_closed_store_has_ended_its_connections_and_refuses_calls() {
    use meldframe_host::Store;
    let Some(url) = common::database_url() else {
        eprintln!("SKIPPED: DATABASE_URL is not set");
        return;
    };
    let schema = common::unique_schema();
    let store = PgStore::connect_in_schema(&url, &schema).unwrap();
    let room = meldframe_server::room_key("ws_1", "file_a");
    assert_eq!(store.latest_seq(&room).unwrap(), 0);
    store.close();
    assert!(store.latest_seq(&room).is_err());
    // A second close is harmless, and so is closing the memory backing.
    store.close();
    meldframe_server::Backing::memory().close();
    drop(store);
    PgStore::drop_schema(&url, &schema).unwrap();
}
