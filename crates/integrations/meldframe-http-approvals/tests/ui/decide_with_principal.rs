// E0308: `Approver::decide` takes a `PersonRef`; a plain `Principal` is refused by the compiler, an agent's included.
use meldframe_http_approvals::Approver;
use meldframe_principal::Principal;

fn answer(approver: &dyn Approver) {
    let agent = Principal::new("ws_1", "agent:a");
    let _ = approver.decide(&agent, "apr_x", true);
}

fn main() {}
