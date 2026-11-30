//! The loop task of the machine (wasm): one cycle per wake or timer, for as long as the half is
//! not dropped or replaced, and the awaits of a cycle (the load, the ops in order, the route
//! requests). The state it reads and writes is the parent module's, on the one thread the browser
//! gives the app.

use super::{Cycle, MACHINE, with};
use crate::fetch;
use meldframe_net_core::{NoAnswer, op_body, ops_path, snapshot_path};
use std::sync::atomic::Ordering;

/// The loop: one cycle per wake or timer, for as long as the half is not dropped or replaced.
pub(super) async fn run(gen_id: u64) {
    loop {
        let prepared = with(gen_id, |m| (m.prepare(), m.stopped));
        // `None`: the half is gone (the slot is another's or empty), the loop ends without it.
        let Some((cycle, stopped)) = prepared else {
            break;
        };
        // A dropped half asks for nothing more: `settle` closes its socket and ends the loop.
        if !stopped {
            perform(gen_id, cycle).await;
        }
        // `None` of `settle` (the half is dropped) and `None` of `with` (the slot is gone) both
        // end the loop.
        let Some(Some(sleep)) = with(gen_id, |m| m.settle()) else {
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

/// Carry out the awaits of a cycle: the load, then the ops one after the other, then the route
/// requests (the native half runs the routes on threads of their own; here they wait their turn,
/// and the next cycle picks up whatever arrived meanwhile).
async fn perform(gen_id: u64, cycle: Cycle) {
    if cycle.load {
        let config = with(gen_id, |m| m.config.clone());
        if let Some(config) = config {
            let answer = fetch::call(
                &config,
                meldframe_net_core::Method::Get,
                &snapshot_path(&config.file),
                None,
            )
            .await;
            let _ = with(gen_id, |m| m.loaded_answer(answer));
        }
    }
    for job in cycle.jobs {
        // The connection was lost while an earlier op of this cycle was sent: the app sends
        // everything again, and the rest of this cycle is not sent.
        let state = with(gen_id, |m| {
            (m.epoch.load(Ordering::SeqCst), m.config.clone())
        });
        let Some((now_epoch, config)) = state else {
            return;
        };
        if now_epoch != job.epoch {
            break;
        }
        let answer = fetch::call(
            &config,
            meldframe_net_core::Method::Post,
            &ops_path(&config.file),
            Some(&op_body(&job.op)),
        )
        .await;
        let stop = with(gen_id, |m| m.op_answer(job.epoch, job.op, answer));
        if stop.unwrap_or(true) {
            break;
        }
    }
    for call in cycle.calls {
        let config = with(gen_id, |m| m.config.clone());
        let Some(config) = config else { return };
        let answer = fetch::call(&config, call.method, &call.path, call.body.as_deref()).await;
        let _ = with(gen_id, |m| match answer {
            Ok((status, text)) => m.action((call.answer)(status, text)),
            Err(NoAnswer) => m.action(call.failure),
        });
    }
}
