//! The sessions of the memory adapter: begin with the cap of ten, look up under the limits, touch, and the ways one ends.

use meldframe_auth::SessionLimits;

use super::{MemoryIdentity, SessionRow};
use crate::store::check_time;
use crate::{
    EndReason, Ended, IdentityError, MAX_SESSIONS_PER_PERSON, NewSession, PersonId, Session,
    SessionName, Started, Subject,
};

impl MemoryIdentity {
    /// The sessions of a person that are alive at `now`, oldest first (ties in the order they began).
    pub(super) fn live_of(
        &self,
        person: &PersonId,
        now: u64,
        limits: &SessionLimits,
    ) -> Vec<Session> {
        let mut rows: Vec<&SessionRow> = self
            .sessions
            .values()
            .filter(|r| &r.session.person == person && r.session.is_live(now, limits))
            .collect();
        rows.sort_by_key(|r| (r.session.created_ms, r.seq));
        rows.into_iter().map(|r| r.session.clone()).collect()
    }

    /// The sessions of a person that hold a slot of the ten at `now`, oldest first: not ended and not run out of
    /// time. A session that seems to be from the future (the clock went back since it began) holds a slot too, so
    /// that a clock stepping back and forward again cannot bring the person over ten; `find` still refuses it.
    fn holding_of(&self, person: &PersonId, now: u64, limits: &SessionLimits) -> Vec<Session> {
        let mut rows: Vec<&SessionRow> = self
            .sessions
            .values()
            .filter(|r| {
                let s = &r.session;
                &s.person == person
                    && s.ended.is_none()
                    && now.saturating_sub(s.created_ms) < limits.absolute_ms
                    && now.saturating_sub(s.last_seen_ms) < limits.idle_ms
            })
            .collect();
        rows.sort_by_key(|r| (r.session.created_ms, r.seq));
        rows.into_iter().map(|r| r.session.clone()).collect()
    }

    pub(super) fn start(
        &mut self,
        new: NewSession,
        now: u64,
        limits: &SessionLimits,
    ) -> Result<Started, IdentityError> {
        check_time(now)?;
        let person = self
            .people
            .get(&new.person)
            .ok_or(IdentityError::UnknownPerson)?;
        if person.is_disabled() {
            return Err(IdentityError::Disabled);
        }
        let member = self
            .memberships
            .iter()
            .any(|m| m.person == new.person && m.workspace == new.workspace);
        if !member {
            return Err(IdentityError::NotAMember);
        }
        if self.sessions.contains_key(&new.name) {
            return Err(IdentityError::IdTaken);
        }
        let live = self.holding_of(&new.person, now, limits);
        let excess = (live.len() + 1).saturating_sub(MAX_SESSIONS_PER_PERSON);
        let evicted: Vec<SessionName> = live.into_iter().take(excess).map(|s| s.name).collect();
        for name in &evicted {
            self.end_one(name, now, EndReason::Evicted);
        }
        let session = Session {
            name: new.name.clone(),
            person: new.person.clone(),
            workspace: new.workspace.clone(),
            idp_sid: new.idp_sid().map(str::to_owned),
            created_ms: now,
            last_seen_ms: now,
            ended: None,
        };
        let seq = self.next_seq;
        self.next_seq += 1;
        self.sessions.insert(
            new.name,
            SessionRow {
                seq,
                session: session.clone(),
            },
        );
        Ok(Started { session, evicted })
    }

    pub(super) fn find(
        &self,
        name: &SessionName,
        now: u64,
        limits: &SessionLimits,
    ) -> Result<Option<Session>, IdentityError> {
        check_time(now)?;
        Ok(self
            .sessions
            .get(name)
            .filter(|r| r.session.is_live(now, limits))
            .map(|r| r.session.clone()))
    }

    pub(super) fn touch(
        &mut self,
        name: &SessionName,
        at: u64,
        limits: &SessionLimits,
    ) -> Result<(), IdentityError> {
        check_time(at)?;
        if let Some(row) = self.sessions.get_mut(name)
            && row.session.is_live(at, limits)
        {
            row.session.last_seen_ms = row.session.last_seen_ms.max(at);
        }
        Ok(())
    }

    /// End one session that has not ended. True when this call ended it.
    pub(super) fn end_one(&mut self, name: &SessionName, now: u64, reason: EndReason) -> bool {
        match self.sessions.get_mut(name) {
            Some(row) if row.session.ended.is_none() => {
                row.session.ended = Some(Ended { at_ms: now, reason });
                true
            }
            _ => false,
        }
    }

    /// The sessions of `person` that have not ended, oldest first, over their limits or not.
    fn open_of(&self, person: &PersonId) -> Vec<SessionName> {
        let mut rows: Vec<&SessionRow> = self
            .sessions
            .values()
            .filter(|r| &r.session.person == person && r.session.ended.is_none())
            .collect();
        rows.sort_by_key(|r| (r.session.created_ms, r.seq));
        rows.into_iter().map(|r| r.session.name.clone()).collect()
    }

    /// End every session of `person` that has not ended, and name them.
    pub(super) fn end_all_of(
        &mut self,
        person: &PersonId,
        now: u64,
        reason: EndReason,
    ) -> Vec<SessionName> {
        let open = self.open_of(person);
        for name in &open {
            self.end_one(name, now, reason);
        }
        open
    }

    pub(super) fn logout(
        &mut self,
        issuer: &str,
        sub: Option<&str>,
        sid: Option<&str>,
        now: u64,
    ) -> Result<Vec<SessionName>, IdentityError> {
        check_time(now)?;
        if sub.is_none() && sid.is_none() {
            return Err(IdentityError::NoLogoutTarget);
        }
        // The person a `sub` names, at this issuer: a subject that does not read as one names nobody.
        let named = sub
            .and_then(|s| Subject::new(issuer, s).ok())
            .and_then(|s| self.by_subject.get(&s).cloned());
        let issued_here = |person: &PersonId| {
            self.people
                .get(person)
                .is_some_and(|p| p.subject.issuer() == issuer)
        };
        let mut hit: Vec<&SessionRow> = self
            .sessions
            .values()
            .filter(|r| r.session.ended.is_none() && issued_here(&r.session.person))
            .filter(|r| sid.is_some() && r.session.idp_sid.as_deref() == sid)
            .filter(|r| sub.is_none() || named.as_ref() == Some(&r.session.person))
            .collect();
        hit.sort_by_key(|r| (r.session.created_ms, r.seq));
        let mut ended: Vec<SessionName> = hit.into_iter().map(|r| r.session.name.clone()).collect();
        if ended.is_empty()
            && let Some(person) = &named
        {
            ended = self.open_of(person);
        }
        let reason = EndReason::BackChannel;
        for name in &ended {
            self.end_one(name, now, reason);
        }
        Ok(ended)
    }
}
