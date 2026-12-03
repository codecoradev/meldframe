// E0308: a plain `Principal` is not a `PersonRef`; only `as_person` makes one.
use meldframe_principal::{PersonRef, Principal};

fn answer(_who: PersonRef<'_>) {}

fn main() {
    let p = Principal::new("ws_1", "agent:a");
    answer(&p);
}
