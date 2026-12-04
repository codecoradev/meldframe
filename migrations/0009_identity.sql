-- E2.1, E2.2, E2.4 (ADR-0022, slice 8): who a person is and what they allowed, kept beside the log. The Postgres adapter of
-- `meldframe_identity::IdentityStore` (crate `meldframe-identity-pg`) reads and writes these tables; the rules that decide
-- (the limits of a session, the deny of a grant, the bounds, the backoff) are Rust and are never copied here, so what
-- follows repeats only the shape and the bounds of one row and the few things a bug in an adapter must not be able to
-- store: a second live grant for one person and client, a session that comes back, a grant that is un-revoked, an event
-- that is edited.
--
-- Time is never taken from the database: every `*_ms` column is written from the `now_ms` the caller passed, so a clock
-- that the tests move is the clock of the rows. The one exception is the retention trigger of `auth_events`, which has
-- no argument to take it from (below).
--
-- Names that are secrets are never stored: a session or a login attempt is keyed by the SHA-256 of its cookie (64
-- lower-case hexadecimal digits), a client is looked up by the SHA-256 of its id, and no table holds an email, an address
-- or a token. The login attempt holds the `state`, the `nonce` and the PKCE verifier of one login because the callback
-- must compare them; it lives ten minutes and is deleted by the statement that reads it.
--
-- Every adapter call that changes more than one row, or counts before it inserts, runs in one transaction under
-- `pg_advisory_xact_lock` (keyed by the schema and a name of its own: `identity-people`, `identity-person:<id>`,
-- `identity-workspace:<id>`, `identity-attempts`, `identity-refused-events`), so the caps (people, ten sessions for a
-- person, 1,000 live login attempts, 20 and 100 live grants, the refused sign-ins of a day) hold when calls run at once.

create table people (
  id             text primary key check (id ~ '^per_[a-z2-7]{20}$'),
  issuer         text not null check (octet_length(issuer) between 1 and 512),
  subject        text not null check (octet_length(subject) between 1 and 255),
  display_name   text not null check (char_length(display_name) between 1 and 128),
  disabled_at_ms bigint check (disabled_at_ms is null or disabled_at_ms >= 0),
  -- A person is a subject of one issuer, never an email: the same subject at another issuer is another person.
  unique (issuer, subject)
);

create table workspaces (
  id       text primary key check (id ~ '^ws_[a-z2-7]{20}$'),
  name     text not null check (octet_length(name) between 1 and 128),
  owner_id text not null references people(id) on delete cascade
);

create index workspaces_owner on workspaces (owner_id);

-- `seq` is the order rows were made in: the personal workspace of a person is their first membership.
create table memberships (
  seq          bigserial primary key,
  workspace_id text not null references workspaces(id) on delete cascade,
  person_id    text not null references people(id) on delete cascade,
  role         text not null check (role in ('owner')),
  unique (workspace_id, person_id)
);

create index memberships_person on memberships (person_id, seq);

-- The sign-up allow-list: subjects (issuer and subject) that may become people.
create table allowed_subjects (
  issuer  text not null check (octet_length(issuer) between 1 and 512),
  subject text not null check (octet_length(subject) between 1 and 255),
  primary key (issuer, subject)
);

-- A sign-in session. `seq` tells two sessions that began in one millisecond apart. A session is never un-ended, its last
-- use only rises, and an ended session's last use never moves (the guard below), so a late write cannot bring it back.
-- The row stays after it ends, so the reason can be read, until the janitor removes it.
create table sign_in_sessions (
  seq          bigserial not null unique,
  id_hash      text primary key check (id_hash ~ '^[0-9a-f]{64}$'),
  person_id    text not null references people(id) on delete cascade,
  workspace_id text not null references workspaces(id) on delete cascade,
  idp_sid      text check (idp_sid is null or octet_length(idp_sid) between 1 and 255),
  created_ms   bigint not null check (created_ms >= 0),
  last_seen_ms bigint not null check (last_seen_ms >= created_ms),
  ended_at_ms  bigint check (ended_at_ms is null or ended_at_ms >= 0),
  end_reason   text check (end_reason in ('signed_out', 'signed_out_everywhere', 'back_channel', 'evicted', 'person_disabled')),
  check ((ended_at_ms is null) = (end_reason is null)),
  -- The session is in a workspace its person belongs to (ADR-0006: the workspace of a principal comes only from here).
  foreign key (workspace_id, person_id) references memberships (workspace_id, person_id) on delete cascade
);

create index sign_in_sessions_open on sign_in_sessions (person_id) where ended_at_ms is null;
create index sign_in_sessions_sid on sign_in_sessions (idp_sid) where idp_sid is not null and ended_at_ms is null;

-- One login: read once and deleted by the statement that reads it, found by the SHA-256 of its login cookie.
create table login_attempts (
  name_hash  text primary key check (name_hash ~ '^[0-9a-f]{64}$'),
  state      text not null check (octet_length(state) between 43 and 128 and state ~ '^[A-Za-z0-9._~-]+$'),
  nonce      text not null check (octet_length(nonce) between 43 and 128 and nonce ~ '^[A-Za-z0-9._~-]+$'),
  verifier   text not null check (octet_length(verifier) between 43 and 128 and verifier ~ '^[A-Za-z0-9._~-]+$'),
  return_to  text not null check (octet_length(return_to) between 1 and 512 and left(return_to, 1) = '/'),
  created_ms bigint not null check (created_ms >= 0)
);

create index login_attempts_created on login_attempts (created_ms);

-- The `jti` of the logout tokens taken, each until its token could no longer be read (`until_ms`). Nothing calls it yet:
-- ADR-0022 slice 12 keeps its set in memory; the table is the shared form of the same set, for more than one process.
create table backchannel_jti (
  issuer   text not null check (octet_length(issuer) between 1 and 512),
  jti      text not null check (octet_length(jti) between 1 and 255),
  until_ms bigint not null check (until_ms >= 0),
  primary key (issuer, jti)
);

create index backchannel_jti_until on backchannel_jti (until_ms);

-- An agent's grant: one person, one OAuth client. Grants are never memory-only and never removed by the janitor; a
-- revoked grant stays for ever and a new grant of the pair is a new row. `client_hash` is the lookup key with the
-- person (the adapter writes it; the guard below checks it is the SHA-256 of `client_id`). `cap` is the set of risk tiers,
-- least risky first.
create table agent_grants (
  seq             bigserial not null unique,
  id              text primary key check (id ~ '^gr_[a-z2-7]{20}$'),
  person_id       text not null references people(id) on delete cascade,
  workspace_id    text not null references workspaces(id) on delete cascade,
  client_id       text not null check (octet_length(client_id) between 1 and 2048 and client_id ~ '^[!-~]+$'),
  client_hash     text not null check (client_hash ~ '^[0-9a-f]{64}$'),
  label           text not null check (char_length(label) between 1 and 128),
  state           text not null check (state in ('pending', 'active', 'revoked')),
  cap             text not null check (cap in ('read', 'change', 'delete', 'read,change', 'read,delete', 'change,delete', 'read,change,delete')),
  created_ms      bigint not null check (created_ms >= 0),
  last_used_ms    bigint check (last_used_ms is null or last_used_ms >= 0),
  revoked_ms      bigint check (revoked_ms is null or revoked_ms >= 0),
  revoke_reason   text check (revoke_reason in ('revoked', 'denied', 'person_disabled')),
  confirmed_ms    bigint check (confirmed_ms is null or confirmed_ms >= 0),
  idp_revoke      text not null default 'none' check (idp_revoke in ('none', 'queued', 'confirmed', 'failed', 'cancelled')),
  attempts        integer not null default 0 check (attempts >= 0),
  next_attempt_ms bigint check (next_attempt_ms is null or next_attempt_ms >= 0),
  not_before_ms   bigint check (not_before_ms is null or not_before_ms >= 0),
  foreign key (workspace_id, person_id) references memberships (workspace_id, person_id) on delete cascade,
  -- Revoked means a time and a reason, and nothing else has either.
  check ((state = 'revoked') = (revoked_ms is not null)),
  check ((state = 'revoked') = (revoke_reason is not null)),
  -- A call to the provider is owed, waits, was answered or gave up only for a grant that is revoked.
  check (idp_revoke = 'none' or state = 'revoked'),
  -- A call that waits has its time, and only a call that waits has one.
  check ((idp_revoke = 'queued') = (next_attempt_ms is not null)),
  -- A confirmation has its time, never before the revoke it confirms.
  check ((idp_revoke = 'confirmed') = (confirmed_ms is not null)),
  check (confirmed_ms is null or confirmed_ms >= revoked_ms)
);

-- One live (pending or active) grant for each person and client: the rule the whole deny stands on.
create unique index agent_grants_one_live on agent_grants (person_id, client_hash) where state in ('pending', 'active');
create index agent_grants_pair on agent_grants (person_id, client_hash, seq);
create index agent_grants_live_workspace on agent_grants (workspace_id) where state in ('pending', 'active');
create index agent_grants_due on agent_grants (next_attempt_ms) where idp_revoke = 'queued';

-- The auth log: ids and codes only (no address, token, email or name). The subject only on a refused sign-in, an opaque
-- id, so that a flood of refused attempts is one row per subject per day (the unique index) and at most 1,000 rows a day
-- (the adapter, under a lock); erasing a person's subject is the one update the guard allows. `day` is the UTC day of
-- `at_ms`.
create table auth_events (
  id           bigserial primary key,
  kind         text not null check (kind in (
    'sign_in', 'sign_in_refused', 'sign_out', 'back_channel_end', 'grant_created', 'grant_approved', 'grant_revoked',
    'grant_allowed_again', 'grant_refused', 'idp_revoke')),
  person_id    text check (person_id is null or person_id ~ '^per_[a-z2-7]{20}$'),
  workspace_id text check (workspace_id is null or workspace_id ~ '^ws_[a-z2-7]{20}$'),
  grant_id     text check (grant_id is null or grant_id ~ '^gr_[a-z2-7]{20}$'),
  code         text not null check (code ~ '^[a-z0-9_]{1,64}$'),
  subject      text check (subject is null or (kind = 'sign_in_refused' and octet_length(subject) between 1 and 255)),
  at_ms        bigint not null check (at_ms >= 0),
  day          bigint generated always as (at_ms / 86400000) stored
);

create unique index auth_events_refused_once_a_day on auth_events (subject, day) where kind = 'sign_in_refused' and subject is not null;
create index auth_events_at on auth_events (at_ms);
create index auth_events_person on auth_events (person_id, id) where person_id is not null;
create index auth_events_refused_day on auth_events (day) where kind = 'sign_in_refused';

-- ---------------------------------------------------------------------------------------------------------------------
-- Guards. Each repeats a rule the adapter already keeps, so a bug there, or a hand-written statement, cannot store what
-- the rule forbids. Only a hostile role that drops the trigger gets round them (a separate owner role for the migrations
-- is the stronger form and is a later hardening, as ADR-0022 says).

-- A person keeps their id, and the time they were disabled is the first one.
create function people_guard() returns trigger as $$
begin
  if new.id is distinct from old.id then
    raise exception 'a person keeps their id';
  end if;
  if old.disabled_at_ms is not null and new.disabled_at_ms is distinct from old.disabled_at_ms then
    raise exception 'a person is disabled once, at the first time';
  end if;
  return new;
end;
$$ language plpgsql;

create trigger people_guard before update on people
  for each row execute function people_guard();

-- A session keeps what it was made with, its last use only rises, and once it has ended nothing about it changes.
create function sign_in_sessions_guard() returns trigger as $$
begin
  if (new.seq, new.id_hash, new.person_id, new.workspace_id, new.idp_sid, new.created_ms)
     is distinct from (old.seq, old.id_hash, old.person_id, old.workspace_id, old.idp_sid, old.created_ms) then
    raise exception 'a session keeps what it was made with';
  end if;
  if old.ended_at_ms is not null
     and (new.ended_at_ms is distinct from old.ended_at_ms
          or new.end_reason is distinct from old.end_reason
          or new.last_seen_ms is distinct from old.last_seen_ms) then
    raise exception 'a session that ended never changes';
  end if;
  if new.last_seen_ms < old.last_seen_ms then
    raise exception 'the last use of a session only rises';
  end if;
  return new;
end;
$$ language plpgsql;

create trigger sign_in_sessions_guard before update on sign_in_sessions
  for each row execute function sign_in_sessions_guard();

-- A grant is made pending or active and has not been revoked; it keeps what it was made with; its state only moves
-- forward (pending to active or revoked, active to revoked) and a revoked grant never lives again; the time it was
-- revoked and the reason are written once; a confirmation is final; the bound and the last use only rise; and the
-- client key is the SHA-256 of the client id.
create function agent_grants_guard() returns trigger as $$
begin
  if new.client_hash <> encode(sha256(convert_to(new.client_id, 'UTF8')), 'hex') then
    raise exception 'the client key of a grant is the SHA-256 of its client id';
  end if;
  if tg_op = 'INSERT' then
    if new.state = 'revoked' or new.idp_revoke <> 'none' or new.attempts <> 0 then
      raise exception 'a grant is made pending or active and has no call to the provider';
    end if;
    return new;
  end if;
  if (new.seq, new.id, new.person_id, new.workspace_id, new.client_id, new.client_hash, new.label, new.created_ms)
     is distinct from (old.seq, old.id, old.person_id, old.workspace_id, old.client_id, old.client_hash, old.label, old.created_ms) then
    raise exception 'a grant keeps what it was made with';
  end if;
  if old.state = 'revoked' and (new.state <> 'revoked'
       or new.revoked_ms is distinct from old.revoked_ms
       or new.revoke_reason is distinct from old.revoke_reason
       or new.cap is distinct from old.cap) then
    raise exception 'a revoked grant never changes its state, its time, its reason or its cap';
  end if;
  if old.state = 'active' and new.state = 'pending' then
    raise exception 'an active grant is never pending again';
  end if;
  if old.idp_revoke = 'confirmed' and (new.idp_revoke <> 'confirmed' or new.confirmed_ms is distinct from old.confirmed_ms) then
    raise exception 'a confirmed revoke is final';
  end if;
  if old.not_before_ms is not null and (new.not_before_ms is null or new.not_before_ms < old.not_before_ms) then
    raise exception 'the bound of a grant only rises';
  end if;
  if old.last_used_ms is not null and (new.last_used_ms is null or new.last_used_ms < old.last_used_ms) then
    raise exception 'the last use of a grant only rises';
  end if;
  return new;
end;
$$ language plpgsql;

create trigger agent_grants_guard before insert or update on agent_grants
  for each row execute function agent_grants_guard();

-- `auth_events` is append-only in the sense `calls` is, with the two ways a row leaves its place that the ADR allows. An
-- update may only erase the subject of a row that has one (set it to NULL with every other column unchanged: the
-- erasure of a person). A delete is refused unless the row is older than the retention, 90 days, measured on the
-- database's clock because a trigger has no argument; the hourly job passes the same cut and the two cannot disagree
-- by more than the skew of two clocks, and nothing else can delete a row. No setting takes part.
create function auth_events_guard() returns trigger as $$
begin
  if tg_op = 'UPDATE' then
    if new.subject is not null or old.subject is null
       or (new.id, new.kind, new.person_id, new.workspace_id, new.grant_id, new.code, new.at_ms)
          is distinct from (old.id, old.kind, old.person_id, old.workspace_id, old.grant_id, old.code, old.at_ms) then
      raise exception 'auth events are append-only';
    end if;
    return new;
  end if;
  if old.at_ms >= (extract(epoch from clock_timestamp()) * 1000)::bigint - 7776000000 then
    raise exception 'auth events are append-only: a row is removed only after 90 days';
  end if;
  return old;
end;
$$ language plpgsql;

create trigger auth_events_guard before update or delete on auth_events
  for each row execute function auth_events_guard();

create function auth_events_no_truncate() returns trigger as $$
begin
  raise exception 'auth events are append-only';
end;
$$ language plpgsql;

create trigger auth_events_no_truncate before truncate on auth_events
  for each statement execute function auth_events_no_truncate();
