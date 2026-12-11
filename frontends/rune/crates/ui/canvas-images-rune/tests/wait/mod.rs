//! Waiting for the decoders of an image host in a test, as a window does by being woken.

use canvas_images_rune::ImageHost;

/// How long a test waits for the decoders, in seconds, and how often it looks, in milliseconds (a test's own timing, not a value of
/// the interface).
const WAIT_SECS: u64 = 60;
const LOOK_MS: u64 = 5;

/// `settle` until nothing is decoding.
pub fn wait_decoded(host: &ImageHost) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(WAIT_SECS);
    loop {
        host.settle();
        if host.decoding() == 0 {
            return;
        }
        assert!(
            std::time::Instant::now() < until,
            "the decoders did not finish"
        );
        std::thread::sleep(std::time::Duration::from_millis(LOOK_MS));
    }
}
