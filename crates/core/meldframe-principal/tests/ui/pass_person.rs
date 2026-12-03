// Compiles: the one way to a `PersonRef` is `as_person` on a principal that is a person.
use meldframe_principal::{PersonRef, Principal};

fn answer(who: PersonRef<'_>) -> &str {
    who.actor()
}

fn main() {
    let p = Principal::person("ws_1", "person:per_a");
    let _ = answer(p.as_person().unwrap());
}
