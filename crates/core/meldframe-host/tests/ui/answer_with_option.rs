// E0308: `as_person` answers `None` for an agent, and an `Option` is not a `PersonRef`: the caller has to look at it.
use meldframe_host::approvals::Approvals;
use meldframe_principal::Principal;

fn main() {
    let mut approvals = Approvals::new(1_000);
    let agent = Principal::new("ws_1", "agent:a");
    let _ = approvals.answer(agent.as_person(), "apr_x", true, 0);
}
