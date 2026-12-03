//! The in-memory adapter passes the shared identity contract.

// Under WASM these tests run through wasm-bindgen-test (`just wasm-test`), from the same source as the native run.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use meldframe_identity::MemoryIdentity;

fn make() -> Option<MemoryIdentity> {
    Some(MemoryIdentity::new())
}

meldframe_identity::store_contract!(make);
