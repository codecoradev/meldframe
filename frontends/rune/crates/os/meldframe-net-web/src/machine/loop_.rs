//! The loop task of the machine (wasm only): one cycle per wake or timer, for as long as the half is not dropped or replaced. A cycle
//! is the link's: begin, the socket commands, each request it hands out, settle, the socket commands, and a sleep that a wake cuts
//! short.

use super::{MACHINE, do_socket_cmds, with};
use crate::fetch;

/// The loop: one cycle per wake or timer, for as long as the half is not dropped or replaced.
pub(super) async fn run(gen_id: u64) {
    // `None` of `with`: the half is gone (the slot is another's or empty), the loop ends without it.
    while let Some(began) = with(gen_id, |m| m.link.begin_cycle()) {
        do_socket_cmds(gen_id);
        // The app asked to sign in: the browser leaves for the provider, so nothing else is worth doing this cycle.
        if with(gen_id, |m| m.link.take_sign_in()) == Some(true) {
            crate::signin::leave();
        }
        // A dropped half asks for nothing more: `settle` closes its socket and ends the loop.
        if began && !requests(gen_id).await {
            break;
        }
        // `None` of `settle` (the half is dropped) and `None` of `with` (the slot is gone) both end the loop; a dropped half still
        // has its socket to close.
        let settled = with(gen_id, |m| m.link.settle());
        do_socket_cmds(gen_id);
        let Some(Some(sleep)) = settled else {
            break;
        };
        if sleep > 0 {
            let sleeper = with(gen_id, |m| m.sleeper.clone());
            match sleeper {
                Some(s) => s.wait(sleep).await,
                // The half is gone (another took the slot): the loop ends without it.
                None => break,
            }
        }
    }
    // Leave the slot to a half of this generation (a newer half has taken it already).
    MACHINE.with(|m| {
        let mut slot = m.borrow_mut();
        if slot.as_ref().is_some_and(|x| x.gen_id == gen_id) {
            *slot = None;
        }
    });
}

/// Make the requests the link hands out, one at a time (the load, the ops in order, the route requests, the poll), and give each
/// answer back. `false` when the half is gone.
async fn requests(gen_id: u64) -> bool {
    loop {
        let next = with(gen_id, |m| (m.link.next_fetch(), m.config.clone()));
        let Some((fetch, config)) = next else {
            return false;
        };
        let Some(request) = fetch else {
            return true;
        };
        let answer = fetch::call(
            &config,
            request.method,
            &request.path,
            request.body.as_deref(),
        )
        .await;
        if with(gen_id, |m| m.link.fetched(answer)).is_none() {
            return false;
        }
    }
}
