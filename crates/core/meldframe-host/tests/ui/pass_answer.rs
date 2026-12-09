// Compiles: the one way to answer is a `PersonRef` from `as_person` of a principal that is a person.
use meldframe_host::approvals::Approvals;
use meldframe_principal::Principal;

fn main() {
    let mut approvals = Approvals::new(1_000);
    let person = Principal::person("ws_1", "person:per_abc");
    if let Some(who) = person.as_person() {
        let _ = approvals.answer(who, "apr_x", true, 0);
    }
}
