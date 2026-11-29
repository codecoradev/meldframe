//! The short answer a connection gets when the server does not take it: a fixed HTTP response written without a task.

use std::io::{Read, Write};
use std::net::Shutdown;
use tokio::net::TcpStream;

/// Why a connection was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Turned {
    /// Every connection place of the server is taken.
    Full,
    /// The address already holds its share of the places.
    PerAddress,
}

impl Turned {
    /// The whole answer: a status line, three headers and a JSON error body, the same shape as every other refusal.
    /// A fixed text, so the cost of a refusal does not depend on what the client sends.
    fn answer(self) -> &'static [u8] {
        match self {
            Turned::Full => {
                b"HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: 140\r\nRetry-After: 1\r\nConnection: close\r\n\r\n{\"error\":{\"code\":\"connections_full\",\"message\":\"the server holds the most connections it takes; connect again in a moment\",\"retryable\":true}}"
            }
            Turned::PerAddress => {
                b"HTTP/1.1 429 Too Many Requests\r\nContent-Type: application/json\r\nContent-Length: 159\r\nRetry-After: 1\r\nConnection: close\r\n\r\n{\"error\":{\"code\":\"connections_per_address\",\"message\":\"this address already holds the most connections it may; close one, then connect again\",\"retryable\":true}}"
            }
        }
    }
}

/// Answer `io` with the refusal and close it. It never waits and never reads the request: the socket is made a plain
/// non-blocking one, whatever the client sent already (at most 1 KiB, so that closing does not reset the connection
/// and lose the answer) is dropped, the fixed answer goes into the empty send buffer in one write (a write that
/// does not fit whole is cut: the client sees a closed connection, as before), the sending side is shut and the
/// socket is dropped. Time and memory are a handful of system calls and a 1 KiB stack buffer for each refused
/// connection, and nothing outlives the call, so a crowd of clients costs the accept loop that and no place.
pub(crate) fn refuse(io: TcpStream, why: Turned) {
    let Ok(mut plain) = io.into_std() else { return };
    let mut sink = [0u8; 1024];
    let _ = plain.read(&mut sink);
    let _ = plain.write(why.answer());
    let _ = plain.shutdown(Shutdown::Write);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `Content-Length` of each fixed answer is the length of its body.
    #[test]
    fn the_length_of_each_answer_is_right() {
        for why in [Turned::Full, Turned::PerAddress] {
            let text = std::str::from_utf8(why.answer()).unwrap();
            let (head, body) = text.split_once("\r\n\r\n").unwrap();
            let named: usize = head
                .lines()
                .find_map(|l| l.strip_prefix("Content-Length: "))
                .unwrap()
                .parse()
                .unwrap();
            assert_eq!(named, body.len(), "{why:?}");
            assert!(serde_json::from_str::<serde_json::Value>(body).is_ok());
        }
    }
}
