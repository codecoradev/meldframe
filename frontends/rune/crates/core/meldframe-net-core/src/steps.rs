//! The small steps both drivers do the same way, written once: the message of a resubscribe, the
//! write that loses the connection when it fails, and the bookkeeping of the timers. The native
//! driver (`meldframe-net`) and the browser's (`meldframe-net-web`) call these on their own socket
//! types ([`TextSocket`]) and their own moments ([`Waits`]); MM3 keeps them from being written
//! twice.

use meldframe_protocol::ClientMsg;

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

/// The timers a driver waits on, over a moment of its own clock (`T`: the native driver passes
/// `Instant`, the browser's a millisecond `Moment`). The bookkeeping (`later`, `due`, `earliest`,
/// `clear`) is here, so no driver writes it twice.
#[derive(Debug)]
pub struct Waits<T, L> {
    inner: Vec<(T, L)>,
}

impl<T, L: Copy> Waits<T, L>
where
    T: Copy + Ord,
{
    pub fn new() -> Waits<T, L> {
        Waits { inner: Vec::new() }
    }

    /// Remember a timer of `after_ms` (bounded where a `Duration` does not go), due at `when(ms)`.
    pub fn later(&mut self, after_ms: u64, what: L, when: impl Fn(u64) -> T) {
        let ms = after_ms.min(u64::from(u32::MAX));
        self.inner.push((when(ms), what));
    }

    /// Split off what is due at `now`, oldest questions first, and keep the rest.
    pub fn due(&mut self, now: T) -> Vec<L> {
        let (due, waiting): (Vec<_>, Vec<_>) = self.inner.drain(..).partition(|w| w.0 <= now);
        self.inner = waiting;
        due.into_iter().map(|(_, what)| what).collect()
    }

    /// The earliest moment anything is due, for the sleep between cycles.
    pub fn earliest(&self) -> Option<T> {
        self.inner.iter().map(|w| w.0).min()
    }

    /// Forget every timer (a halted app has none to keep).
    pub fn clear(&mut self) {
        self.inner.clear();
    }
}

impl<T, L: Copy> Default for Waits<T, L>
where
    T: Copy + Ord,
{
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
        // The clock of the test: milliseconds of a counter. `when` adds nothing of its own, so the bound
        // that is tested is the one `Waits::later` puts on the delay (a `Duration` cannot hold more).
        let mut clock = 0u64;
        let mut waits = Waits::<u64, u8>::new();
        waits.later(u64::MAX, 1, |ms| clock + ms);
        assert_eq!(waits.earliest(), Some(u64::from(u32::MAX)));
        assert_eq!(waits.due(clock).len(), 0);
        clock = waits.earliest().expect("a timer");
        assert_eq!(waits.due(clock), vec![1]);
        assert!(waits.earliest().is_none());
        // A delay under the bound is kept as it is.
        waits.later(250, 2, |ms| clock + ms);
        assert_eq!(waits.earliest(), Some(clock + 250));
    }
}
