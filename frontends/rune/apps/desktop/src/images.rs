//! The images of the canvas in the shell: the asks of the host half (`canvas_images_rune::ImageHost`) go to the network half as requests for bytes and what comes back goes to the host, which decides everything about an image.

use crate::State;
use canvas_ui_rune::Assets;
use meldframe_net_core::Fetched;
use rune::Tx;

/// The code of an asset the server does not have: the web cache's (`packages/web-assets`).
const NOT_FOUND: &str = "asset_not_found";

impl State {
    /// The host half of the images, for a test that answers its asks itself.
    #[doc(hidden)]
    pub fn images(&self) -> &canvas_images_rune::ImageHost {
        &self.images
    }

    /// Settle the images the decoders finished, and ask the network half for the bytes of the assets the scene names and nobody has
    /// asked for (a few at a time, the ones on the screen first), and ask the window for a frame at the time an answer that did not come
    /// is to be asked for again. The window calls it from `poll`, which runs on every frame and every wake, after the handlers and
    /// before the view commits; `t` is the frame's clock in seconds, on which the wake is asked. True when an image changed state, so
    /// the view is built again.
    pub(crate) fn pump_images(&mut self, t: f64, tx: &mut Tx) -> bool {
        let before = self.images.assets().version();
        self.images.settle();
        let now = (self.clock)();
        let asks = self.images.pump_at(&self.app, now);
        if let Some(due) = self.images.next_due() {
            tx.wake_at(t + due.saturating_sub(now) as f64 / 1000.0);
        }
        for id in asks {
            // No network half, no bytes: the ask stays out until a caller answers it (`State::asset_arrived`).
            if let Some(net) = &self.net {
                net.fetch_asset(&id);
            }
        }
        self.images.assets().version() != before
    }

    /// What the request for the bytes of an asset came to. True when an image changed state: a refused one is settled at once, and a
    /// good one is decoded on another thread and settled by a later `poll` (the decoder wakes the window).
    pub fn asset_arrived(&mut self, id: &str, fetched: Fetched) -> bool {
        let before = self.images.assets().version();
        match fetched {
            Fetched::Bytes(bytes) => self.images.bytes(id, bytes),
            Fetched::Missing => self.images.missing(id, NOT_FOUND),
            Fetched::Failed(code) => self.images.failed(id, code),
        }
        self.images.assets().version() != before
    }
}
