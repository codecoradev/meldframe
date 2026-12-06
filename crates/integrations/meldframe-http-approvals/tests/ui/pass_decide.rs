// Compiles: the one way to reach `decide` is a `PersonRef` from `as_person` of a principal that is a person.
use meldframe_http_approvals::Approver;
use meldframe_principal::Principal;

fn answer(approver: &dyn Approver) {
    let person = Principal::person("ws_1", "person:per_abc");
    if let Some(who) = person.as_person() {
        let _ = approver.decide(who, "apr_x", true);
    }
}

fn main() {}
