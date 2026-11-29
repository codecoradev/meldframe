//! The seed of the jitter of a wait: a small integer mix of a text and a number that the app already knows, so that the
//! waits of clients that lost the same server at the same moment differ, with no clock, no random source and no I/O.
//!
//! The seed of a reconnect is the actor (`Replica::actor`) and the last instant the app saw (`Link`: the `now_ms` of the
//! last attempt, frame or tick); the seed of the retry of a refused subscribe is the same actor and instant; the seed of the retry of an op is its key and the instant of the refusal. The app does not
//! know the file id (the shell loads the file), so it is not part of the seed. Two tabs of one actor on one file differ
//! because they lose the connection at different instants, and the shell's tick (one a second, from its own start) puts
//! those instants on different milliseconds. Two clients of the same actor whose last seen instant is the same millisecond
//! get the same wait: that is accepted, a herd of such clients is no wider than the clock tick allows and the rest of the
//! spread stays. The same inputs always give the same seed, so a replayed session gives the same schedule.

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
const GOLDEN: u64 = 0x9e37_79b9_7f4a_7c15;

/// The splitmix64 finaliser: every input bit reaches every output bit.
fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A seed from a name (an actor or an op key) and an instant in milliseconds: FNV-1a over the bytes of the name, then the
/// instant, then the mix above.
pub fn seed(name: &str, at_ms: u64) -> u64 {
    let hash = name.bytes().fold(FNV_OFFSET, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(FNV_PRIME)
    });
    mix(hash ^ mix(at_ms.wrapping_add(GOLDEN)))
}

/// A number in `0..=width` that follows from `seed` and `step`: the same pair gives the same number, and a step further
/// on gives an unrelated one.
pub fn spread(seed: u64, step: u32, width: u64) -> u64 {
    mix(seed.wrapping_add(u64::from(step).wrapping_mul(GOLDEN))) % width.saturating_add(1)
}
