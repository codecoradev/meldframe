//! The housekeeping after the requests of a cycle: what is due, the ping, the socket a subscribe asked for, the poll and the probe, and
//! how long the loop may sleep.

use super::{Later, Link};
use crate::{Action, PING_MS, TICK_MS};
use meldframe_protocol::ClientMsg;

impl Link {
    /// Run what is due (the timers the app asked for, the tick, the ping, the poll and the probe), open the socket a subscribe
    /// asked for, and say how long the loop may sleep (in milliseconds, at least 1, or 0 when a poll is wanted now). `None` ends the loop (the shell dropped the
    /// link). The driver then does [`Link::take_socket_cmds`].
    pub fn settle(&mut self) -> Option<u64> {
        if self.stopped {
            self.drop_socket();
            return None;
        }
        let now = self.mono();
        for what in self.waits.due(super::Moment::at(now)) {
            let now_ms = self.now_ms();
            self.action(match what {
                Later::Reconnect => Action::Reconnect { now_ms },
                Later::Tick => Action::Tick { now_ms },
            });
        }
        if self.next_tick.due_at(now) {
            self.next_tick = self.after_ms(TICK_MS);
            let now_ms = self.now_ms();
            self.action(Action::Tick { now_ms });
        }
        if self.next_ping.is_some_and(|t| t.due_at(now)) {
            self.next_ping = Some(self.after_ms(PING_MS));
            if !self.send(&ClientMsg::Ping {}) {
                self.lost();
            }
        }
        // The socket a subscribe asked for opens here, after the requests of the cycle, so the shell sees the load's answer first.
        self.socket_housekeeping();
        self.poll_housekeeping();
        let now = self.mono();
        let due = self
            .waits
            .earliest()
            .into_iter()
            .chain([self.next_tick])
            .chain(self.next_ping)
            .chain(self.poll_earliest())
            .min();
        if self.poll_wanted() {
            // A poll is due: the loop makes it at once, with no sleep.
            return Some(0);
        }
        Some(due.map_or(TICK_MS, |t| t.until(now).max(1)))
    }
}
