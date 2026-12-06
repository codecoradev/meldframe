-- ADR-0022, slice 16a2: the call log says whose agent a call was. `grant_id` is the id of the agent grant the caller
-- connected with (`agent_grants.id` of 0009), taken from the principal of the call (`Principal::grant_id`): NULL for a
-- person, for a development token and for any call written before this migration, so every old row stays valid and
-- reads as "no grant". It holds an id and nothing else of the credential: no token, no client id, no subject.
--
-- The shape is the one `agent_grants.id` has. There is no foreign key on purpose: `calls` is the table that has no
-- cascade (a call stays when a person, and with them their grants, is removed), and a log row must never be refused or
-- lost because a grant is not where the join expects it. The join is the query: `calls.grant_id = agent_grants.id`.
--
-- `calls` stays append-only: adding a column fires no row trigger, `calls_no_update` (0005) still refuses an UPDATE of
-- any column, `grant_id` included, and nothing here deletes a row.

alter table calls
  add column grant_id text check (grant_id is null or grant_id ~ '^gr_[a-z2-7]{20}$');

-- What an agent did under one grant, newest last. Partial: most rows (a person's) have none.
create index calls_grant on calls (grant_id, id) where grant_id is not null;
