//! The login attempts of the memory adapter: begin under the cap of live ones. Reading one deletes it, in the trait impl.

use super::MemoryIdentity;
use crate::store::check_time;
use crate::{AttemptName, IdentityError, MAX_LIVE_ATTEMPTS, NewLoginAttempt};

impl MemoryIdentity {
    pub(super) fn begin(
        &mut self,
        name: &AttemptName,
        attempt: NewLoginAttempt,
        now: u64,
    ) -> Result<(), IdentityError> {
        check_time(now)?;
        if self.attempts.contains_key(name) {
            return Err(IdentityError::IdTaken);
        }
        let live = self.attempts.values().filter(|a| a.is_live(now)).count();
        if live >= MAX_LIVE_ATTEMPTS {
            return Err(IdentityError::AttemptsFull);
        }
        self.attempts.insert(name.clone(), attempt.begun(now));
        Ok(())
    }
}
