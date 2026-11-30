//! The small steps both drivers do the same way, written once: the message of a resubscribe, the
//! write that loses the connection when it fails, and the due time of a timer. The native driver
//! (`meldframe-net`) and the browser's (`meldframe-net-web`) call these on their own socket types
//! ([`TextSocket`]); MM3 keeps them from being written twice.

use meldframe_protocol::ClientMsg;
use std::time::{Duration, Instant};

/// A socket either half owns: a text frame in, taken or not. Each `os` crate implements it for its
/// own socket; a frame the socket cannot take yet is `false`, and the caller loses the connection.
pub trait TextSocket {
    fn send_text(&self, text: String) -> bool;
}

/// Write a message on the socket; a socket that cannot take it (or none) is `false`.
pub fn send_on<S: TextSocket>(socket: Option<&S>, message: &ClientMsg) -> bool {
    match (socket, serde_json::to_string(message)) {
        (Some(socket), Ok(text)) => socket.send_text(text),
        _ => false,
    }
}

/// The subscribe that heals a resync on the socket that is open: the id to remember (the next of
/// the driver's `s{n}` names) and the message to write. The id is a value the reader of the
/// answers compares against (`Heard` asks for the one the driver waits for).
pub fn resubscribe(next: &mut u64, room: &str, after_seq: u64) -> (String, ClientMsg) {
    *next += 1;
    let id = format!("s{next}");
    let message = ClientMsg::Subscribe {
        id: id.clone(),
        room: room.to_string(),
        since_seq: Some(after_seq),
    };
    (id, message)
}

/// The timers a driver waits on: what is due and when. Both halves push the same way (`later`),
/// so the bookkeeping is here and no driver writes it twice.
#[derive(Debug)]
pub struct Waits<L> {
    inner: Vec<(Instant, L)>,
    _copy: std::marker::PhantomData<fn(L)>,
}

impl<L: Copy> Waits<L> {
    pub fn new() -> Waits<L> {
        Waits {
            inner: Vec::new(),
            _copy: std::marker::PhantomData,
        }
    }

    /// Remember a timer of `after_ms` (bounded where a `Duration` does not go).
    pub fn later(&mut self, after_ms: u64, what: L) {
        self.inner.push((
            Instant::now() + Duration::from_millis(after_ms.min(u64::from(u32::MAX))),
            what,
        ));
    }

    /// Split off what is due, oldest questions first, and keep the rest.
    pub fn due(&mut self, now: Instant) -> Vec<L> {
        let (due, waiting): (Vec<_>, Vec<_>) = self.inner.drain(..).partition(|w| w.0 <= now);
        self.inner = waiting;
        due.into_iter().map(|(_, what)| what).collect()
    }

    /// The earliest instant anything is due, for the sleep between cycles.
    pub fn earliest(&self) -> Option<Instant> {
        self.inner.iter().map(|w| w.0).min()
    }

    /// Forget every timer (a halted app has none to keep).
    pub fn clear(&mut self) {
        self.inner.clear();
    }
}

impl<L: Copy> Default for Waits<L> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Taken;
    impl TextSocket for Taken {
        fn send_text(&self, _text: String) -> bool {
            true
        }
    }

    #[test]
    fn the_send_of_a_socket_that_cannot_take_it_loses_the_connection() {
        let ping = ClientMsg::Ping {};
        assert!(!send_on::<Taken>(None, &ping));
        assert!(send_on(Some(&Taken), &ping));
    }

    #[test]
    fn the_resubscribe_names_the_next_s_and_carries_the_cursor() {
        let mut next = 0;
        let (id, message) = resubscribe(&mut next, "file_dev", 12);
        assert_eq!(next, 1);
        assert_eq!(id, "s1");
        match message {
            ClientMsg::Subscribe {
                id,
                room,
                since_seq,
            } => {
                assert_eq!(
                    (id.as_str(), room.as_str(), since_seq),
                    ("s1", "file_dev", Some(12))
                );
            }
            other => panic!("a subscribe, not {other:?}"),
        }
        let (id2, _) = resubscribe(&mut next, "f", 0);
        assert_eq!(id2, "s2");
    }

    #[test]
    fn the_due_time_of_a_timer_is_bounded_and_in_the_future() {
        let mut waits = Waits::<u8>::new();
        waits.later(u64::MAX, 1);
        assert!(waits.earliest().is_some_and(|t| t > Instant::now()));
        assert!(waits.earliest().is_some_and(|t| {
            t <= Instant::now() + Duration::from_secs(u32::MAX as u64) + Duration::from_secs(2)
        }));
        assert_eq!(waits.due(Instant::now()).len(), 0);
    }
}
