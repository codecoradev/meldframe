//! The requests of a cycle, one at a time and in order: the load, the ops, the route requests behind the other effects, and the poll.
//! The driver asks for the next one, makes it, and gives the answer back; nothing else of the link runs while one is out (a
//! cycle is not a thing that can be interleaved), so a request that never answers gives itself up (the driver's abort) and the app
//! backs off.

use super::{Fetch, InFlight, Link};
use crate::request::{Answer, Method, NoAnswer};
use crate::{Action, of_load, op_body, ops_path, snapshot_path};
use meldframe_app_model::OutOp;
use meldframe_app_model::wire::Wire;

impl Link {
    /// The next request of the cycle, or `None` when it has no more (or the link is stopped). Order: the load, the ops (while the
    /// connection they were made for is the one there is), the route requests, then the poll.
    pub fn next_fetch(&mut self) -> Option<Fetch> {
        if self.stopped || self.in_flight.is_some() {
            return None;
        }
        if std::mem::take(&mut self.load_wanted) {
            self.in_flight = Some(InFlight::Load);
            return Some(Fetch {
                method: Method::Get,
                path: snapshot_path(&self.file),
                body: None,
            });
        }
        if let Some(job) = self.jobs.pop_front() {
            // The connection was lost while an earlier op of this cycle was sent: the app sends everything again, and the rest of
            // this cycle's ops are not sent.
            if job.epoch == self.epoch {
                let fetch = Fetch {
                    method: Method::Post,
                    path: ops_path(&self.file),
                    body: Some(op_body(&job.op)),
                };
                self.in_flight = Some(InFlight::Op(job));
                return Some(fetch);
            }
            self.jobs.clear();
        }
        if let Some(call) = self.calls.pop_front() {
            let fetch = Fetch {
                method: call.method,
                path: call.path.clone(),
                body: call.body.clone(),
            };
            self.in_flight = Some(InFlight::Call(call));
            return Some(fetch);
        }
        self.poll_fetch()
    }

    /// The answer of the request [`Link::next_fetch`] handed out (`Err` when no answer came: the fetch failed, or the answer is not
    /// text within the bound; the status and the text of any other come as they are).
    pub fn fetched(&mut self, answer: Result<Answer, NoAnswer>) {
        match self.in_flight.take() {
            Some(InFlight::Load) => self.loaded_answer(answer),
            Some(InFlight::Op(job)) => {
                if self.op_answer(job.epoch, job.op, answer) {
                    self.jobs.clear();
                }
            }
            Some(InFlight::Call(call)) => {
                let action = match answer {
                    Ok((status, text)) => (call.answer)(status, text),
                    Err(NoAnswer) => call.failure,
                };
                self.action(action);
            }
            Some(InFlight::Poll { round }) => self.poll_answer(round, answer),
            None => {}
        }
    }

    /// The answer of the load: the file (an empty one for a 404), or what is wrong with reaching the server. A failure is told as a
    /// problem and as a lost connection, so the app's own backoff decides when to try again (its next `Subscribe` loads the file
    /// first).
    fn loaded_answer(&mut self, answer: Result<Answer, NoAnswer>) {
        let outcome = of_load(answer, self.now_ms());
        // A load opens no socket, whichever asked for it: its `Reload` makes the app subscribe from the number of the file it now
        // holds, and that `Subscribe` opens the one socket (or starts the polling).
        self.loaded |= outcome.loaded;
        self.problem(outcome.problem);
        for action in outcome.actions {
            self.action(action);
        }
    }

    /// The answer of one op: `true` when the sender must stop. A failure ends the connection's epoch (the later ops of the cycle
    /// depend on this one), and the app sends every unconfirmed op again.
    fn op_answer(&mut self, epoch: u64, op: OutOp, answer: Result<Answer, NoAnswer>) -> bool {
        match answer {
            // The live event confirms an accepted op; on the polling transport the next poll comes soon to bring it.
            Ok((200, _)) => {
                self.poll_after_op();
                false
            }
            // Anything else is a refusal: the app layer reads the body (it may come from a proxy).
            Ok((status, text)) => {
                let now_ms = self.now_ms();
                self.action(Action::Wire {
                    wire: Wire::OpRefused {
                        now_ms,
                        key: op.key,
                        status,
                        body: text,
                    },
                });
                false
            }
            Err(NoAnswer) => {
                // End the epoch here, before the next job is looked at (the next cycle could send it first, ahead of the op it
                // depends on). A failure of an epoch that was already over says nothing about the current connection.
                if self.epoch == epoch {
                    self.epoch += 1;
                    self.input.push_back(super::Input::PostFailed);
                    self.ask_for_cycle();
                }
                true
            }
        }
    }
}
