//! The handle that changes what a running fake does: the switches, the delay, the clock, the keys and the person.

use crate::Key;
use crate::endsession;
use crate::state::{Clock, Delivery, Fault, Person, Shared};
use std::sync::Arc;
use std::time::Duration;

/// Changes what a running fake does: the switches, the clock skew, the delay, the keys and the person.
#[derive(Debug, Clone)]
pub struct Control(Arc<Shared>);

impl Control {
    pub(crate) fn new(shared: Arc<Shared>) -> Control {
        Control(shared)
    }

    /// Turns a switch on or off.
    pub fn set(&self, fault: Fault, on: bool) {
        let mut g = self.0.lock();
        g.faults.retain(|f| *f != fault);
        if on {
            g.faults.push(fault);
        }
    }

    /// Everything back to the start: no switch, no delay, no skew, key `A` alone, and the person of the settings. What
    /// the fake has issued or recorded since stays.
    pub fn reset(&self) {
        let mut g = self.0.lock();
        g.faults.clear();
        g.delay = Duration::ZERO;
        g.skew = 0;
        g.published = vec![Key::A];
        g.signer = Key::A;
        g.person = self.0.settings.person.clone();
    }

    /// Every endpoint waits `delay` before it answers (zero: no wait).
    pub fn slow(&self, delay: Duration) {
        self.0.lock().delay = delay;
    }

    /// The fake's clock runs `secs` ahead of the one it is given (behind when negative), in the times of its tokens.
    pub fn skew(&self, secs: i64) {
        self.0.lock().skew = secs;
    }

    /// Which keys the key set shows. The signing key is not changed.
    pub fn publish(&self, keys: &[Key]) {
        self.0.lock().published = keys.to_vec();
    }

    /// Which key signs from now on. The key set is not changed, so a key that is not published signs tokens that
    /// no one can verify.
    pub fn sign_with(&self, key: Key) {
        self.0.lock().signer = key;
    }

    /// The person `/authorize` signs in, or `None` when the person cancels.
    pub fn person(&self, person: Option<Person>) {
        self.0.lock().person = person;
    }

    /// Posts a logout token for `sub` and `sid` (at least one) to the back-channel address of `client_id`, with the
    /// switches in force, and records how it went. `None` when nothing was tried: no such client, no address, or neither
    /// `sub` nor `sid`.
    pub async fn deliver_logout(
        &self,
        client_id: &str,
        sub: Option<&str>,
        sid: Option<&str>,
    ) -> Option<Delivery> {
        endsession::deliver(&self.0, client_id, sub, sid).await
    }

    /// Every back-channel delivery made so far, in order.
    pub fn deliveries(&self) -> Vec<Delivery> {
        self.0.lock().deliveries.clone()
    }

    /// The clock of the settings, to move it.
    pub fn clock(&self) -> Clock {
        self.0.settings.clock.clone()
    }

    /// An access token as the token endpoint writes it, with the switches in force, without a flow.
    pub fn access_token(
        &self,
        client_id: &str,
        sub: &str,
        scope: &[&str],
        resource: &str,
    ) -> String {
        let scope: Vec<String> = scope.iter().map(|w| (*w).to_owned()).collect();
        self.0
            .access_token(client_id, sub, "sid-direct", &scope, resource)
    }

    /// An ID token as the token endpoint writes it, with the switches in force, without a flow.
    pub fn id_token(&self, client_id: &str, sub: &str, nonce: Option<&str>) -> String {
        self.0
            .id_token(client_id, sub, "sid-direct", nonce, Some("Test Person"))
    }
}
