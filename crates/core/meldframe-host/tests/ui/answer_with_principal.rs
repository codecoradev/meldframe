// E0308: `Approvals::answer` takes a `PersonRef`; a plain `Principal` is refused by the compiler, an agent's included.
use meldframe_host::approvals::Approvals;
use meldframe_principal::Principal;

fn main() {
    let mut approvals = Approvals::new(1_000);
    let agent = Principal::new("ws_1", "agent:a");
    let _ = approvals.answer(&agent, "apr_x", true, 0);
}
