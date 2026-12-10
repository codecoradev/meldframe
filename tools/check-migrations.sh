#!/usr/bin/env bash
# Migration check: apply every file in migrations/ in order to a brand-new empty database and assert the schema
# contract (schema version on every stored file, op and snapshot; append-only ops). Needs a Postgres server.
#   ADMIN_DATABASE_URL  connection to any database on the server, used to create and drop the scratch database
#                       (default postgres://postgres@127.0.0.1:5433/postgres, see scripts/pg-start.sh).
set -euo pipefail
cd "$(dirname "$0")/.."

# Two files with one number prefix mean two stacks took the same number: the sqlx migrator would refuse the second at
# run time, so fail here, where the one that lands second can see it and renumber.
DUPLICATES=$(ls migrations/*.sql 2>/dev/null | sed 's|.*/||; s|_.*||' | sort | uniq -d)
if [ -n "$DUPLICATES" ]; then
  echo "FAIL: more than one file in migrations/ has the number $(echo $DUPLICATES | tr ' ' ',') (renumber the one that landed second)" >&2
  exit 1
fi

ADMIN_URL=${ADMIN_DATABASE_URL:-postgres://postgres@127.0.0.1:5433/postgres}
DB="meldframe_migrate_$$"
# Same host and credentials as the admin URL, other database name.
URL="${ADMIN_URL%/*}/$DB"
VERSION=$(grep -oE 'SCHEMA_VERSION: u32 = [0-9]+' crates/core/meldframe-protocol/src/version.rs | grep -oE '[0-9]+$')
[ -n "$VERSION" ] || { echo "FAIL: cannot read SCHEMA_VERSION from the protocol crate" >&2; exit 1; }

psql "$ADMIN_URL" -q -v ON_ERROR_STOP=1 -c "create database $DB"
# A second scratch database, for the check that rows written before a migration stay valid after it (sections 7 and 8).
DB_OLD="meldframe_migrate_old_$$"
OLD_URL="${ADMIN_URL%/*}/$DB_OLD"
trap 'psql "$ADMIN_URL" -q -c "drop database if exists $DB" -c "drop database if exists $DB_OLD" >/dev/null 2>&1 || true' EXIT

echo "[1/8] migrations apply to an empty database"
shopt -s nullglob
FILES=(migrations/*.sql)
[ ${#FILES[@]} -gt 0 ] || { echo "FAIL: no migrations found" >&2; exit 1; }
for f in "${FILES[@]}"; do
  echo "  $f"
  psql "$URL" -q -v ON_ERROR_STOP=1 -f "$f" >/dev/null
done

echo "[2/8] every stored file, op and snapshot carries a schema version"
psql "$URL" -q -v ON_ERROR_STOP=1 -v v="$VERSION" <<'SQL'
do $$
declare t text;
begin
  foreach t in array array['files', 'ops', 'snapshots'] loop
    if not exists (
      select 1 from information_schema.columns
      where table_name = t and column_name = 'schema_version' and is_nullable = 'NO' and data_type = 'integer'
    ) then
      raise exception 'table % has no NOT NULL integer schema_version column', t;
    end if;
  end loop;
end $$;

-- The version the protocol crate declares is accepted.
insert into files (id, schema_version, workspace_id, name) values ('f1', :v, 'ws', 'f1');
insert into ops (file_id, seq, idempotency_key, actor, command, schema_version, bytes)
  values ('f1', 1, 'k1', 'a1', '{"type":"removeNode","id":"n"}', :v, 0);
insert into snapshots (file_id, seq, state, schema_version) values ('f1', 1, '{}', :v);

-- A missing or non-positive version is refused.
do $$
begin
  begin insert into files (id, workspace_id, name) values ('f2', 'ws', 'f2'); raise exception 'files accepted a missing schema_version';
  exception when not_null_violation then null; end;
  begin insert into files (id, schema_version, workspace_id, name) values ('f2', 0, 'ws', 'f2'); raise exception 'files accepted version 0';
  exception when check_violation then null; end;
  begin
    insert into ops (file_id, seq, idempotency_key, actor, command, schema_version, bytes) values ('f1', 2, 'k2', 'a', '{}', 0, 0);
    raise exception 'ops accepted version 0';
  exception when check_violation then null; end;
  begin insert into snapshots (file_id, seq, state, schema_version) values ('f1', 2, '{}', 0);
    raise exception 'snapshots accepted version 0';
  exception when check_violation then null; end;
end $$;
SQL

echo "[3/8] ops and calls are append-only; ops are idempotent per actor and file"
psql "$URL" -q -v ON_ERROR_STOP=1 <<'SQL'
do $$
begin
  insert into calls (at_ms, workspace_id, actor, tool, file, risk, decision, outcome)
    values (1, 'ws', 'a1', 'paint', 'f1', 'change', 'allow', 'ok');
  begin update calls set outcome = 'x';
    raise exception 'a call was updated';
  exception when others then
    if sqlerrm not like 'calls are append-only%' then raise; end if;
  end;
  begin insert into calls (at_ms, workspace_id, actor, tool, file, risk, decision, outcome)
      values (1, 'ws', 'a1', 'paint', 'f1', 'huge', 'allow', 'ok');
    raise exception 'an unknown risk was accepted';
  exception when check_violation then null; end;

  -- ADR-0022, slice 16a2: `grant_id` is nullable (a person's call, a development token's, every row from before
  -- 0010), has the shape of `agent_grants.id`, and is as append-only as the rest of the row.
  if (select grant_id from calls where actor = 'a1') is not null then raise exception 'an old-style row has a grant id'; end if;
  insert into calls (at_ms, workspace_id, actor, grant_id, tool, file, risk, decision, outcome)
    values (2, 'ws', 'agent:gr_abcdefghijklmnopqrst', 'gr_abcdefghijklmnopqrst', 'paint', 'f1', 'change', 'allow', 'ok');
  if (select count(*) from calls where grant_id = 'gr_abcdefghijklmnopqrst') <> 1 then raise exception 'a grant id was not stored'; end if;
  -- The shape, as the identity migration has it: `gr_` and 20 characters of `a-z2-7`, nothing before, after or empty.
  begin insert into calls (at_ms, workspace_id, actor, grant_id, tool, file, outcome)
      values (3, 'ws', 'a', 'gr_short', 't', 'f', 'ok');
    raise exception 'a short grant id was accepted';
  exception when check_violation then null; end;
  begin insert into calls (at_ms, workspace_id, actor, grant_id, tool, file, outcome)
      values (3, 'ws', 'a', 'gr_ABCDEFGHIJKLMNOPQRST', 't', 'f', 'ok');
    raise exception 'an upper-case grant id was accepted';
  exception when check_violation then null; end;
  begin insert into calls (at_ms, workspace_id, actor, grant_id, tool, file, outcome)
      values (3, 'ws', 'a', 'gr_abcdefghijklmnopqrs1', 't', 'f', 'ok');
    raise exception 'a grant id with a 1 was accepted';
  exception when check_violation then null; end;
  begin insert into calls (at_ms, workspace_id, actor, grant_id, tool, file, outcome)
      values (3, 'ws', 'a', 'gr_abcdefghijklmnopqrst' || E'\n', 't', 'f', 'ok');
    raise exception 'a grant id with a trailing newline was accepted';
  exception when check_violation then null; end;
  begin insert into calls (at_ms, workspace_id, actor, grant_id, tool, file, outcome)
      values (3, 'ws', 'a', '', 't', 'f', 'ok');
    raise exception 'an empty grant id was accepted';
  exception when check_violation then null; end;
  begin update calls set grant_id = null where grant_id is not null;
    raise exception 'a grant id was erased from a call';
  exception when others then
    if sqlerrm not like 'calls are append-only%' then raise; end if;
  end;
  begin update calls set grant_id = 'gr_aaaaaaaaaaaaaaaaaaaa' where grant_id is null;
    raise exception 'a grant id was put on an old call';
  exception when others then
    if sqlerrm not like 'calls are append-only%' then raise; end if;
  end;
end $$;
SQL
psql "$URL" -q -v ON_ERROR_STOP=1 <<'SQL'
do $$
begin
  begin update ops set actor = 'b' where file_id = 'f1' and seq = 1;
    raise exception 'an op was updated';
  exception when others then
    if sqlerrm not like 'ops are append-only%' then raise; end if;
  end;
  begin insert into ops (file_id, seq, idempotency_key, actor, command, schema_version, bytes)
      values ('f1', 3, 'k1', 'a1', '{}', 1, 0);
    raise exception 'a repeated idempotency key was accepted';
  exception when unique_violation then null; end;
  begin insert into ops (file_id, seq, idempotency_key, actor, command, schema_version, bytes)
      values ('f1', 1, 'k9', 'a1', '{}', 1, 0);
    raise exception 'a repeated seq was accepted';
  exception when unique_violation then null; end;
  begin insert into ops (file_id, seq, idempotency_key, actor, command, schema_version, bytes)
      values ('missing', 1, 'k1', 'a1', '{}', 1, 0);
    raise exception 'an op for an unknown file was accepted';
  exception when foreign_key_violation then null; end;
  -- The key is unique per actor within a file (the Store seam's contract): another actor may reuse it.
  insert into ops (file_id, seq, idempotency_key, actor, command, schema_version, bytes)
    values ('f1', 4, 'k1', 'a2', '{}', 1, 0);
  begin insert into ops (file_id, seq, idempotency_key, actor, command, schema_version, bytes)
      values ('f1', 5, 'k1', 'a2', '{}', 1, 0);
    raise exception 'a repeated key of the same actor was accepted';
  exception when unique_violation then null; end;
  -- Deleting a file removes its history with it.
  delete from files where id = 'f1';
  if exists (select 1 from ops) or exists (select 1 from snapshots) then raise exception 'history outlived its file'; end if;
end $$;
SQL
echo "[4/8] batch headers (ADR-0021): bounds of a row, what an update may change, and the cascade with the file"
psql "$URL" -q -v ON_ERROR_STOP=1 -v v="$VERSION" <<'SQL'
do $$
begin
  insert into files (id, schema_version, workspace_id, name) values ('f3', 1, 'ws', 'f3');
  insert into batch_files (file_id, workspace_id) values ('f3', 'ws');
  insert into batches (file_id, workspace_id, n, actor, key_prefix, tool, commands, written, atomic, rev, first_seq, last_seq, at_ms)
    values ('f3', 'ws', 1, 'agent:a', 'k1', 'apply_commands', 5, 3, true, 1, 1, 3, 10);
  if (select review from batches where file_id = 'f3') <> 'unreviewed' then raise exception 'a header is not unreviewed by default'; end if;
  -- The bounds of one row.
  begin insert into batches (file_id, workspace_id, n, actor, key_prefix, tool, commands, written, atomic, note, rev, first_seq, last_seq, at_ms)
      values ('f3', 'ws', 2, 'a', 'k2', 't', 1, 1, true, repeat('x', 501), 2, 1, 1, 1);
    raise exception 'a note over 500 characters was accepted';
  exception when check_violation then null; end;
  begin insert into batches (file_id, workspace_id, n, actor, key_prefix, tool, commands, written, atomic, review, rev, first_seq, last_seq, at_ms)
      values ('f3', 'ws', 2, 'a', 'k2', 't', 1, 1, true, 'rejected', 2, 1, 1, 1);
    raise exception 'a review state outside the three was accepted';
  exception when check_violation then null; end;
  begin insert into batches (file_id, workspace_id, n, actor, key_prefix, tool, commands, written, atomic, rev, first_seq, last_seq, at_ms)
      values ('f3', 'ws', 0, 'a', 'k2', 't', 1, 1, true, 2, 1, 1, 1);
    raise exception 'batch number 0 was accepted';
  exception when check_violation then null; end;
  begin insert into batches (file_id, workspace_id, n, actor, key_prefix, tool, commands, written, atomic, rev, first_seq, last_seq, at_ms)
      values ('f3', 'ws', 2, 'a', 'k2', 't', 100001, 1, true, 2, 1, 1, 1);
    raise exception 'more than 100000 commands were accepted';
  exception when check_violation then null; end;
  begin insert into batches (file_id, workspace_id, n, actor, key_prefix, tool, commands, written, atomic, rev, first_seq, last_seq, at_ms)
      values ('f3', 'ws', 2, 'a', '', 't', 1, 1, true, 2, 1, 1, 1);
    raise exception 'an empty key prefix was accepted';
  exception when check_violation then null; end;
  begin insert into batches (file_id, workspace_id, n, actor, key_prefix, tool, commands, written, atomic, rev, first_seq, last_seq, at_ms)
      values ('f3', 'ws', 1, 'a', 'k2', 't', 1, 1, true, 2, 1, 1, 1);
    raise exception 'a repeated number was accepted';
  exception when unique_violation then null; end;
  begin insert into batches (file_id, workspace_id, n, actor, key_prefix, tool, commands, written, atomic, rev, first_seq, last_seq, at_ms)
      values ('f3', 'ws', 2, 'agent:a', 'k1', 't', 1, 1, true, 2, 1, 1, 1);
    raise exception 'a repeated actor and key prefix was accepted';
  exception when unique_violation then null; end;
  begin insert into batches (file_id, workspace_id, n, actor, key_prefix, tool, commands, written, atomic, rev, first_seq, last_seq, at_ms)
      values ('missing', 'ws', 1, 'a', 'k', 't', 1, 1, true, 1, 1, 1, 1);
    raise exception 'a header for an unknown file was accepted';
  exception when foreign_key_violation then null; end;
  begin insert into batches (file_id, workspace_id, n, actor, key_prefix, tool, commands, written, atomic, review, rev, first_seq, last_seq, at_ms)
      values ('f3', 'ws', 2, 'a', 'k2', 't', 1, 1, true, 'accepted', 2, 1, 1, 1);
    raise exception 'an accepted header with no one who accepted it was accepted';
  exception when check_violation then null; end;
  begin insert into batches (file_id, workspace_id, n, actor, key_prefix, tool, commands, written, atomic, rev, first_seq, last_seq, at_ms)
      values ('f3', 'ws', 2, 'a', 'k2', 't', 1, 2, true, 2, 1, 1, 1);
    raise exception 'more written than commands was accepted';
  exception when check_violation then null; end;
  begin insert into batches (file_id, workspace_id, n, actor, key_prefix, tool, commands, written, atomic, rev, first_seq, last_seq, at_ms)
      values ('f3', 'ws', 2, 'a', 'k2', 't', 1, 1, true, 2, 5, 4, 1);
    raise exception 'first_seq above last_seq was accepted';
  exception when check_violation then null; end;
  begin insert into batches (file_id, workspace_id, n, actor, key_prefix, tool, commands, written, atomic, rev, first_seq, last_seq, at_ms)
      values ('f3', 'ws', 2, repeat('a', 129), 'k2', 't', 1, 1, true, 2, 1, 1, 1);
    raise exception 'an actor over 128 bytes was accepted';
  exception when check_violation then null; end;
  begin insert into batches (file_id, workspace_id, n, actor, key_prefix, tool, commands, written, atomic, rev, first_seq, last_seq, at_ms)
      values ('f3', 'ws', 2, 'a', 'k2', repeat('t', 65), 1, 1, true, 2, 1, 1, 1);
    raise exception 'a tool over 64 bytes was accepted';
  exception when check_violation then null; end;
  begin insert into batches (file_id, workspace_id, n, actor, key_prefix, tool, commands, written, atomic, review, reviewed_by, reviewed_at_ms, rev, first_seq, last_seq, at_ms)
      values ('f3', 'ws', 2, 'a', 'k2', 't', 1, 1, true, 'accepted', repeat('p', 129), 1, 2, 1, 1, 1);
    raise exception 'a reviewer over 128 bytes was accepted';
  exception when check_violation then null; end;
end $$;

-- What an update may change: written and commands only upward, last_seq only upward, a note only from null, rev only
-- upward, and a review with who and when. Everything else, and every change without a higher rev, is refused.
do $$

begin
  update batches set written = 4, commands = 6, last_seq = 4, rev = 2 where file_id = 'f3' and n = 1;
  update batches set note = 'first', rev = 3 where file_id = 'f3' and n = 1;
  update batches set review = 'accepted', reviewed_by = 'person:p', reviewed_at_ms = 11, rev = 4 where file_id = 'f3' and n = 1;
  update batches set review = 'unreviewed', reviewed_by = 'person:q', reviewed_at_ms = 12, rev = 5 where file_id = 'f3' and n = 1;
  perform 1 from batches where file_id = 'f3' and n = 1 and (written, commands, last_seq, note, rev) = (4, 6, 4, 'first', 5);
  if not found then raise exception 'the allowed updates did not take'; end if;
  begin update batches set written = 3, rev = 6 where file_id = 'f3' and n = 1;
    raise exception 'written was lowered';
  exception when others then if sqlerrm not like 'a batch header only rises%' then raise; end if; end;
  begin update batches set written = 7, rev = 6 where file_id = 'f3' and n = 1;
    raise exception 'written was raised above commands';
  exception when check_violation then null; end;
  begin update batches set commands = 5, rev = 6 where file_id = 'f3' and n = 1;
    raise exception 'commands was lowered';
  exception when others then if sqlerrm not like 'a batch header only rises%' then raise; end if; end;
  begin update batches set last_seq = 3, rev = 6 where file_id = 'f3' and n = 1;
    raise exception 'last_seq was lowered';
  exception when others then if sqlerrm not like 'a batch header only rises%' then raise; end if; end;
  begin update batches set rev = 4 where file_id = 'f3' and n = 1;
    raise exception 'rev was lowered';
  exception when others then if sqlerrm not like 'a batch header only rises%' then raise; end if; end;
  begin update batches set note = 'second', rev = 6 where file_id = 'f3' and n = 1;
    raise exception 'a note was changed';
  exception when others then if sqlerrm not like 'a batch note is set once%' then raise; end if; end;
  begin update batches set note = null, rev = 6 where file_id = 'f3' and n = 1;
    raise exception 'a note was removed';
  exception when others then if sqlerrm not like 'a batch note is set once%' then raise; end if; end;
  begin update batches set actor = 'agent:b', rev = 6 where file_id = 'f3' and n = 1;
    raise exception 'the actor was changed';
  exception when others then if sqlerrm not like 'a batch header keeps its identity%' then raise; end if; end;
  begin update batches set key_prefix = 'k9', rev = 6 where file_id = 'f3' and n = 1;
    raise exception 'the key prefix was changed';
  exception when others then if sqlerrm not like 'a batch header keeps its identity%' then raise; end if; end;
  begin update batches set n = 9 where file_id = 'f3' and n = 1;
    raise exception 'the number was changed';
  exception when others then if sqlerrm not like 'a batch header keeps its identity%' then raise; end if; end;
  begin update batches set first_seq = 0, rev = 6 where file_id = 'f3' and n = 1;
    raise exception 'first_seq was changed';
  exception when others then if sqlerrm not like 'a batch header keeps its identity%' then raise; end if; end;
  begin update batches set at_ms = 99, rev = 6 where file_id = 'f3' and n = 1;
    raise exception 'the time was changed';
  exception when others then if sqlerrm not like 'a batch header keeps its identity%' then raise; end if; end;
  insert into batches (file_id, workspace_id, n, actor, key_prefix, tool, commands, written, atomic, rev, first_seq, last_seq, at_ms)
    values ('f3', 'ws', 2, 'agent:a', 'k2', 'apply_commands', 1, 1, true, 6, 4, 4, 20);
  begin update batches set review = 'needs_review', rev = 7 where file_id = 'f3' and n = 2;
    raise exception 'a review changed without who and when';
  exception when others then if sqlerrm not like 'a review is set together%' then raise; end if; end;
  begin update batches set review = 'needs_review', reviewed_by = null, reviewed_at_ms = null, rev = 6 where file_id = 'f3' and n = 1;
    raise exception 'a review changed with who and when removed';
  exception when others then if sqlerrm not like 'a review is set together%' then raise; end if; end;
  begin update batches set written = 5 where file_id = 'f3' and n = 1;
    raise exception 'a change took no new rev';
  exception when others then if sqlerrm not like 'a change of a batch header takes the next rev%' then raise; end if; end;
  begin update batches set review = 'rejected', rev = 6 where file_id = 'f3' and n = 1;
    raise exception 'a review state outside the three was set';
  exception when check_violation then null; end;
  -- A note over 500 characters on a header that has none (a stored note cannot be changed at all).
  begin update batches set note = repeat('x', 501), rev = 7 where file_id = 'f3' and n = 2;
    raise exception 'a note over 500 characters was set';
  exception when check_violation then null; end;
  -- The counter row only rises in next_n and next_rev, and open headers stay within the headers.
  update batch_files set next_n = 3, next_rev = 9 where file_id = 'f3';
  begin update batch_files set next_n = 2 where file_id = 'f3';
    raise exception 'next_n was lowered';
  exception when others then if sqlerrm not like 'a batch counter only rises%' then raise; end if; end;
  begin update batch_files set next_rev = 8 where file_id = 'f3';
    raise exception 'next_rev was lowered';
  exception when others then if sqlerrm not like 'a batch counter only rises%' then raise; end if; end;
  begin update batch_files set open_headers = 5 where file_id = 'f3';
    raise exception 'more open headers than headers were accepted';
  exception when check_violation then null; end;
  begin update batch_files set workspace_id = 'other' where file_id = 'f3';
    raise exception 'a counter row changed its workspace';
  exception when others then if sqlerrm not like 'a batch counter row keeps its file%' then raise; end if; end;
  -- Deleting a file removes its headers and their counters with it, so a file name that is recreated starts again.
  delete from files where id = 'f3';
  if exists (select 1 from batches) or exists (select 1 from batch_files) then raise exception 'headers outlived their file'; end if;
end $$;
SQL
echo "[5/8] checkpoints (ADR-0023): the shape and bounds of a row, a row never changes, and the cascade with the file"
psql "$URL" -q -v ON_ERROR_STOP=1 <<'SQL'
do $$
begin
  insert into files (id, schema_version, workspace_id, name) values ('f4', 1, 'ws', 'f4');
  insert into checkpoint_files (file_id, workspace_id) values ('f4', 'ws');
  insert into checkpoints (file_id, workspace_id, n, seq, kind, label, by, key, at_ms)
    values ('f4', 'ws', 1, 0, 'manual', 'before the logo', 'person:p', 'k1', 10);
  insert into checkpoints (file_id, workspace_id, n, seq, kind, about, at_ms)
    values ('f4', 'ws', 2, 5, 'runStart', 'agent:a', 11);
  insert into checkpoints (file_id, workspace_id, n, seq, kind, about, by, at_ms)
    values ('f4', 'ws', 3, 5, 'beforeRevert', 'agent:a', 'person:p', 12);
  insert into checkpoints (file_id, workspace_id, n, seq, kind, by, at_ms)
    values ('f4', 'ws', 4, 5, 'beforeRestore', 'person:p', 13);
  -- The bounds and the shape of one row.
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, by, at_ms) values ('f4', 'ws', 5, 1, 'snapshot', 'p', 1);
    raise exception 'a kind outside the four was accepted';
  exception when check_violation then null; end;
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, label, by, at_ms) values ('f4', 'ws', 5, 1, 'manual', repeat('x', 129), 'p', 1);
    raise exception 'a label over 128 characters was accepted';
  exception when check_violation then null; end;
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, label, by, at_ms) values ('f4', 'ws', 5, 1, 'manual', '', 'p', 1);
    raise exception 'an empty label was accepted';
  exception when check_violation then null; end;
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, label, by, at_ms) values ('f4', 'ws', 5, 1, 'beforeRestore', 'x', 'p', 1);
    raise exception 'a label on an automatic kind was accepted';
  exception when check_violation then null; end;
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, label, about, at_ms) values ('f4', 'ws', 5, 1, 'runStart', 'x', 'a', 1);
    raise exception 'a label on a run start was accepted';
  exception when check_violation then null; end;
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, about, by, at_ms) values ('f4', 'ws', 5, 1, 'runStart', 'a', 'p', 1);
    raise exception 'a run start by an actor was accepted';
  exception when check_violation then null; end;
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, at_ms) values ('f4', 'ws', 5, 1, 'runStart', 1);
    raise exception 'a run start about nobody was accepted';
  exception when check_violation then null; end;
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, at_ms) values ('f4', 'ws', 5, 1, 'manual', 1);
    raise exception 'a manual row by nobody was accepted';
  exception when check_violation then null; end;
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, about, by, at_ms) values ('f4', 'ws', 5, 1, 'manual', 'a', 'p', 1);
    raise exception 'a manual row about an actor was accepted';
  exception when check_violation then null; end;
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, about, by, at_ms) values ('f4', 'ws', 5, 1, 'beforeRestore', 'a', 'p', 1);
    raise exception 'a restore about an actor was accepted';
  exception when check_violation then null; end;
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, by, at_ms) values ('f4', 'ws', 5, 1, 'manual', repeat('a', 129), 1);
    raise exception 'an actor over 128 bytes was accepted';
  exception when check_violation then null; end;
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, by, key, at_ms) values ('f4', 'ws', 5, 1, 'manual', 'p', repeat('k', 101), 1);
    raise exception 'a key over 100 bytes was accepted';
  exception when check_violation then null; end;
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, by, at_ms) values ('f4', 'ws', 0, 1, 'manual', 'p', 1);
    raise exception 'checkpoint number 0 was accepted';
  exception when check_violation then null; end;
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, by, at_ms) values ('f4', 'ws', 5, -1, 'manual', 'p', 1);
    raise exception 'a negative seq was accepted';
  exception when check_violation then null; end;
  -- The two unique indexes, the number, and the foreign key.
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, by, key, at_ms) values ('f4', 'ws', 5, 1, 'manual', 'person:p', 'k1', 1);
    raise exception 'a repeated key of one actor was accepted';
  exception when unique_violation then null; end;
  insert into checkpoints (file_id, workspace_id, n, seq, kind, by, key, at_ms) values ('f4', 'ws', 5, 1, 'manual', 'person:q', 'k1', 1);
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, about, at_ms) values ('f4', 'ws', 6, 5, 'runStart', 'agent:a', 1);
    raise exception 'a second run start for one actor and seq was accepted';
  exception when unique_violation then null; end;
  insert into checkpoints (file_id, workspace_id, n, seq, kind, about, at_ms) values ('f4', 'ws', 6, 6, 'runStart', 'agent:a', 1);
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, by, at_ms) values ('f4', 'ws', 6, 1, 'manual', 'p', 1);
    raise exception 'a repeated number was accepted';
  exception when unique_violation then null; end;
  begin insert into checkpoints (file_id, workspace_id, n, seq, kind, by, at_ms) values ('missing', 'ws', 1, 1, 'manual', 'p', 1);
    raise exception 'a checkpoint for an unknown file was accepted';
  exception when foreign_key_violation then null; end;
  -- A row never changes, not even its label.
  begin update checkpoints set label = 'other' where file_id = 'f4' and n = 1;
    raise exception 'a label was changed';
  exception when others then if sqlerrm not like 'a checkpoint never changes%' then raise; end if; end;
  begin update checkpoints set seq = 9 where file_id = 'f4' and n = 2;
    raise exception 'a seq was changed';
  exception when others then if sqlerrm not like 'a checkpoint never changes%' then raise; end if; end;
  -- The counter row: next_n only rises, the shares hold, and the row keeps its file.
  update checkpoint_files set next_n = 7, manual_rows = 2, before_rows = 2, run_rows = 2 where file_id = 'f4';
  begin update checkpoint_files set next_n = 6 where file_id = 'f4';
    raise exception 'next_n was lowered';
  exception when others then if sqlerrm not like 'a checkpoint counter only rises%' then raise; end if; end;
  begin update checkpoint_files set manual_rows = 51 where file_id = 'f4';
    raise exception 'more manual rows than the share were accepted';
  exception when check_violation then null; end;
  begin update checkpoint_files set before_rows = 26 where file_id = 'f4';
    raise exception 'more before rows than the share were accepted';
  exception when check_violation then null; end;
  begin update checkpoint_files set run_rows = 26 where file_id = 'f4';
    raise exception 'more run starts than the share were accepted';
  exception when check_violation then null; end;
  begin update checkpoint_files set workspace_id = 'other' where file_id = 'f4';
    raise exception 'a counter row changed its workspace';
  exception when others then if sqlerrm not like 'a checkpoint counter row keeps its file%' then raise; end if; end;
  -- A roll is a delete of a row, which is allowed; the number it held stays taken by the counter.
  delete from checkpoints where file_id = 'f4' and n = 2;
  -- Deleting a file removes its checkpoints and their counters with it, so a file name that is recreated starts again.
  delete from files where id = 'f4';
  if exists (select 1 from checkpoints) or exists (select 1 from checkpoint_files) then raise exception 'checkpoints outlived their file'; end if;
end $$;
SQL
echo "[6/8] identity (ADR-0022): one person for a subject, a session that ended and a grant that was revoked stay so, one live grant for a person and client, an auth event that is never edited, and the cascade with the person"
psql "$URL" -q -v ON_ERROR_STOP=1 <<'SQL'
create function pg_temp.mkgrant(gid text, cid text, st text) returns void as $$
  insert into agent_grants (id, person_id, workspace_id, client_id, client_hash, label, state, cap, created_ms)
  values (gid, 'per_aaaaaaaaaaaaaaaaaaaa', 'ws_aaaaaaaaaaaaaaaaaaaa', cid,
          encode(sha256(convert_to(cid, 'UTF8')), 'hex'), 'c', st, 'read', 10)
$$ language sql;

insert into people (id, issuer, subject, display_name) values
  ('per_aaaaaaaaaaaaaaaaaaaa', 'https://id.example/', 'u1', 'Ada'),
  ('per_bbbbbbbbbbbbbbbbbbbb', 'https://id.example/', 'u2', 'Eve');
insert into workspaces (id, name, owner_id) values
  ('ws_aaaaaaaaaaaaaaaaaaaa', 'Ada', 'per_aaaaaaaaaaaaaaaaaaaa'),
  ('ws_bbbbbbbbbbbbbbbbbbbb', 'Eve', 'per_bbbbbbbbbbbbbbbbbbbb');
insert into memberships (workspace_id, person_id, role) values
  ('ws_aaaaaaaaaaaaaaaaaaaa', 'per_aaaaaaaaaaaaaaaaaaaa', 'owner'),
  ('ws_bbbbbbbbbbbbbbbbbbbb', 'per_bbbbbbbbbbbbbbbbbbbb', 'owner');

do $$
declare
  now_ms bigint := (extract(epoch from clock_timestamp()) * 1000)::bigint;
  day_ms bigint := 86400000;
begin
  -- A person is a subject of one issuer; the same subject at another issuer is another person.
  begin insert into people (id, issuer, subject, display_name) values ('per_cccccccccccccccccccc', 'https://id.example/', 'u1', 'Dup');
    raise exception 'a second person for one issuer and subject was accepted';
  exception when unique_violation then null; end;
  insert into people (id, issuer, subject, display_name) values ('per_cccccccccccccccccccc', 'https://other.example/', 'u1', 'Other');
  begin insert into people (id, issuer, subject, display_name) values ('per_dddddddddddddddddddd', 'https://id.example/', 'u3', '');
    raise exception 'an empty display name was accepted';
  exception when check_violation then null; end;
  begin insert into people (id, issuer, subject, display_name) values ('Per_dddddddddddddddddddd', 'https://id.example/', 'u3', 'X');
    raise exception 'an id of the wrong shape was accepted';
  exception when check_violation then null; end;
  begin insert into memberships (workspace_id, person_id, role) values ('ws_bbbbbbbbbbbbbbbbbbbb', 'per_cccccccccccccccccccc', 'member');
    raise exception 'a role that is not owner was accepted';
  exception when check_violation then null; end;
  begin update people set id = 'per_dddddddddddddddddddd' where id = 'per_cccccccccccccccccccc';
    raise exception 'a person changed their id';
  exception when others then if sqlerrm not like 'a person keeps their id%' then raise; end if; end;
  update people set disabled_at_ms = 5 where id = 'per_cccccccccccccccccccc';
  begin update people set disabled_at_ms = 6 where id = 'per_cccccccccccccccccccc';
    raise exception 'the time of a disabling was moved';
  exception when others then if sqlerrm not like 'a person is disabled once%' then raise; end if; end;
  begin update people set disabled_at_ms = null where id = 'per_cccccccccccccccccccc';
    raise exception 'a person was enabled again';
  exception when others then if sqlerrm not like 'a person is disabled once%' then raise; end if; end;
  begin insert into allowed_subjects (issuer, subject) values ('https://id.example/', 'x'), ('https://id.example/', 'x');
    raise exception 'a subject was allowed twice';
  exception when unique_violation then null; end;

  -- Sessions: the shape of a row, the workspace of the person, a last use that only rises, and an ended session that
  -- never changes.
  insert into sign_in_sessions (id_hash, person_id, workspace_id, created_ms, last_seen_ms)
    values (repeat('a', 64), 'per_aaaaaaaaaaaaaaaaaaaa', 'ws_aaaaaaaaaaaaaaaaaaaa', 10, 10);
  begin insert into sign_in_sessions (id_hash, person_id, workspace_id, created_ms, last_seen_ms)
    values (repeat('A', 64), 'per_aaaaaaaaaaaaaaaaaaaa', 'ws_aaaaaaaaaaaaaaaaaaaa', 10, 10);
    raise exception 'a session name that is not a lower-case digest was accepted';
  exception when check_violation then null; end;
  begin insert into sign_in_sessions (id_hash, person_id, workspace_id, created_ms, last_seen_ms)
    values (repeat('b', 64), 'per_aaaaaaaaaaaaaaaaaaaa', 'ws_bbbbbbbbbbbbbbbbbbbb', 10, 10);
    raise exception 'a session in a workspace the person is not in was accepted';
  exception when foreign_key_violation then null; end;
  begin insert into sign_in_sessions (id_hash, person_id, workspace_id, created_ms, last_seen_ms)
    values (repeat('c', 64), 'per_aaaaaaaaaaaaaaaaaaaa', 'ws_aaaaaaaaaaaaaaaaaaaa', 10, 9);
    raise exception 'a last use before the start was accepted';
  exception when check_violation then null; end;
  begin insert into sign_in_sessions (id_hash, person_id, workspace_id, created_ms, last_seen_ms, ended_at_ms)
    values (repeat('d', 64), 'per_aaaaaaaaaaaaaaaaaaaa', 'ws_aaaaaaaaaaaaaaaaaaaa', 10, 10, 11);
    raise exception 'an end with no reason was accepted';
  exception when check_violation then null; end;
  begin insert into sign_in_sessions (id_hash, person_id, workspace_id, created_ms, last_seen_ms, end_reason)
    values (repeat('d', 64), 'per_aaaaaaaaaaaaaaaaaaaa', 'ws_aaaaaaaaaaaaaaaaaaaa', 10, 10, 'signed_out');
    raise exception 'a reason with no end was accepted';
  exception when check_violation then null; end;
  begin insert into sign_in_sessions (id_hash, person_id, workspace_id, created_ms, last_seen_ms, ended_at_ms, end_reason)
    values (repeat('d', 64), 'per_aaaaaaaaaaaaaaaaaaaa', 'ws_aaaaaaaaaaaaaaaaaaaa', 10, 10, 11, 'bogus');
    raise exception 'a reason that is not one of ours was accepted';
  exception when check_violation then null; end;
  update sign_in_sessions set last_seen_ms = 20 where id_hash = repeat('a', 64);
  begin update sign_in_sessions set last_seen_ms = 15 where id_hash = repeat('a', 64);
    raise exception 'the last use of a session went back';
  exception when others then if sqlerrm not like 'the last use of a session only rises%' then raise; end if; end;
  begin update sign_in_sessions set created_ms = 1 where id_hash = repeat('a', 64);
    raise exception 'the start of a session was changed';
  exception when others then if sqlerrm not like 'a session keeps what it was made with%' then raise; end if; end;
  update sign_in_sessions set ended_at_ms = 30, end_reason = 'signed_out' where id_hash = repeat('a', 64);
  begin update sign_in_sessions set ended_at_ms = null, end_reason = null where id_hash = repeat('a', 64);
    raise exception 'a session that ended came back';
  exception when others then if sqlerrm not like 'a session that ended never changes%' then raise; end if; end;
  begin update sign_in_sessions set end_reason = 'evicted' where id_hash = repeat('a', 64);
    raise exception 'the reason of an ended session was changed';
  exception when others then if sqlerrm not like 'a session that ended never changes%' then raise; end if; end;
  begin update sign_in_sessions set last_seen_ms = 25 where id_hash = repeat('a', 64);
    raise exception 'an ended session was used';
  exception when others then if sqlerrm not like 'a session that ended never changes%' then raise; end if; end;

  -- A login: the shape of each secret and a return path that stays on the site.
  insert into login_attempts (name_hash, state, nonce, verifier, return_to, created_ms)
    values (repeat('a', 64), repeat('s', 43), repeat('n', 43), repeat('v', 43), '/x', 1);
  begin insert into login_attempts (name_hash, state, nonce, verifier, return_to, created_ms)
    values (repeat('b', 64), repeat('s', 42), repeat('n', 43), repeat('v', 43), '/x', 1);
    raise exception 'a state under 43 bytes was accepted';
  exception when check_violation then null; end;
  begin insert into login_attempts (name_hash, state, nonce, verifier, return_to, created_ms)
    values (repeat('b', 64), repeat('s', 43), repeat('n', 43), repeat('v', 43), 'https://elsewhere.example/', 1);
    raise exception 'a return path that is not a path of the site was accepted';
  exception when check_violation then null; end;
  begin insert into login_attempts (name_hash, state, nonce, verifier, return_to, created_ms)
    values (repeat('b', 63), repeat('s', 43), repeat('n', 43), repeat('v', 43), '/x', 1);
    raise exception 'a login name of the wrong size was accepted';
  exception when check_violation then null; end;
  begin insert into backchannel_jti (issuer, jti, until_ms) values ('https://id.example/', 'j', 1), ('https://id.example/', 'j', 2);
    raise exception 'a logout token id was taken twice';
  exception when unique_violation then null; end;

  -- Grants: one live grant for a person and a client, whatever wrote it.
  perform pg_temp.mkgrant('gr_aaaaaaaaaaaaaaaaaaaa', 'https://agent.example/c1', 'pending');
  begin perform pg_temp.mkgrant('gr_bbbbbbbbbbbbbbbbbbbb', 'https://agent.example/c1', 'pending');
    raise exception 'a second pending grant for one person and client was accepted';
  exception when unique_violation then null; end;
  begin perform pg_temp.mkgrant('gr_bbbbbbbbbbbbbbbbbbbb', 'https://agent.example/c1', 'active');
    raise exception 'an active grant beside a pending one for the same pair was accepted';
  exception when unique_violation then null; end;
  perform pg_temp.mkgrant('gr_cccccccccccccccccccc', 'https://agent.example/c2', 'active');
  begin insert into agent_grants (id, person_id, workspace_id, client_id, client_hash, label, state, cap, created_ms)
    values ('gr_dddddddddddddddddddd', 'per_aaaaaaaaaaaaaaaaaaaa', 'ws_aaaaaaaaaaaaaaaaaaaa', 'https://agent.example/c3', repeat('0', 64), 'c', 'pending', 'read', 10);
    raise exception 'a client key that is not the hash of the client id was accepted';
  exception when others then if sqlerrm not like 'the client key of a grant is the SHA-256%' then raise; end if; end;
  begin insert into agent_grants (id, person_id, workspace_id, client_id, client_hash, label, state, cap, created_ms, revoked_ms, revoke_reason)
    values ('gr_dddddddddddddddddddd', 'per_aaaaaaaaaaaaaaaaaaaa', 'ws_aaaaaaaaaaaaaaaaaaaa', 'https://agent.example/c3',
            encode(sha256(convert_to('https://agent.example/c3', 'UTF8')), 'hex'), 'c', 'revoked', 'read', 10, 11, 'revoked');
    raise exception 'a grant that was made revoked was accepted';
  exception when others then if sqlerrm not like 'a grant is made pending or active%' then raise; end if; end;
  begin insert into agent_grants (id, person_id, workspace_id, client_id, client_hash, label, state, cap, created_ms)
    values ('gr_dddddddddddddddddddd', 'per_aaaaaaaaaaaaaaaaaaaa', 'ws_bbbbbbbbbbbbbbbbbbbb', 'https://agent.example/c3',
            encode(sha256(convert_to('https://agent.example/c3', 'UTF8')), 'hex'), 'c', 'pending', 'read', 10);
    raise exception 'a grant in a workspace the person is not in was accepted';
  exception when foreign_key_violation then null; end;
  begin update agent_grants set cap = 'bogus' where id = 'gr_aaaaaaaaaaaaaaaaaaaa';
    raise exception 'a cap that is not a set of tiers was accepted';
  exception when check_violation then null; end;
  begin update agent_grants set idp_revoke = 'failed' where id = 'gr_aaaaaaaaaaaaaaaaaaaa';
    raise exception 'a call to the provider on a grant that is not revoked was accepted';
  exception when check_violation then null; end;
  begin update agent_grants set state = 'revoked', revoked_ms = 1 where id = 'gr_aaaaaaaaaaaaaaaaaaaa';
    raise exception 'a revoke with no reason was accepted';
  exception when check_violation then null; end;
  begin update agent_grants set label = 'other' where id = 'gr_aaaaaaaaaaaaaaaaaaaa';
    raise exception 'the label of a grant was changed';
  exception when others then if sqlerrm not like 'a grant keeps what it was made with%' then raise; end if; end;
  begin update agent_grants set state = 'pending' where id = 'gr_cccccccccccccccccccc';
    raise exception 'an active grant became pending again';
  exception when others then if sqlerrm not like 'an active grant is never pending again%' then raise; end if; end;
  -- The bound and the last use only rise.
  update agent_grants set not_before_ms = 100, last_used_ms = 100 where id = 'gr_aaaaaaaaaaaaaaaaaaaa';
  begin update agent_grants set not_before_ms = 50 where id = 'gr_aaaaaaaaaaaaaaaaaaaa';
    raise exception 'the bound of a grant went down';
  exception when others then if sqlerrm not like 'the bound of a grant only rises%' then raise; end if; end;
  begin update agent_grants set not_before_ms = null where id = 'gr_aaaaaaaaaaaaaaaaaaaa';
    raise exception 'the bound of a grant was taken away';
  exception when others then if sqlerrm not like 'the bound of a grant only rises%' then raise; end if; end;
  begin update agent_grants set last_used_ms = 50 where id = 'gr_aaaaaaaaaaaaaaaaaaaa';
    raise exception 'the last use of a grant went back';
  exception when others then if sqlerrm not like 'the last use of a grant only rises%' then raise; end if; end;
  -- A revoke is written once, never undone, and a new grant of the pair is a new row.
  update agent_grants set state = 'revoked', revoked_ms = 200, revoke_reason = 'revoked' where id = 'gr_aaaaaaaaaaaaaaaaaaaa';
  begin update agent_grants set state = 'active' where id = 'gr_aaaaaaaaaaaaaaaaaaaa';
    raise exception 'a revoked grant lived again';
  exception when others then if sqlerrm not like 'a revoked grant never changes%' then raise; end if; end;
  begin update agent_grants set revoked_ms = 300 where id = 'gr_aaaaaaaaaaaaaaaaaaaa';
    raise exception 'the time of a revoke was moved';
  exception when others then if sqlerrm not like 'a revoked grant never changes%' then raise; end if; end;
  begin update agent_grants set cap = 'read,change' where id = 'gr_aaaaaaaaaaaaaaaaaaaa';
    raise exception 'the cap of a revoked grant was changed';
  exception when others then if sqlerrm not like 'a revoked grant never changes%' then raise; end if; end;
  perform pg_temp.mkgrant('gr_bbbbbbbbbbbbbbbbbbbb', 'https://agent.example/c1', 'pending');
  begin perform pg_temp.mkgrant('gr_eeeeeeeeeeeeeeeeeeee', 'https://agent.example/c1', 'pending');
    raise exception 'two live grants for one pair were accepted after a revoke';
  exception when unique_violation then null; end;
  -- The call to the provider: it waits with a time, a confirmation never comes before the revoke, and it is final.
  update agent_grants set state = 'revoked', revoked_ms = 30, revoke_reason = 'denied' where id = 'gr_cccccccccccccccccccc';
  begin update agent_grants set idp_revoke = 'queued' where id = 'gr_cccccccccccccccccccc';
    raise exception 'a queued call with no time was accepted';
  exception when check_violation then null; end;
  update agent_grants set idp_revoke = 'queued', next_attempt_ms = 40, attempts = 1 where id = 'gr_cccccccccccccccccccc';
  begin update agent_grants set idp_revoke = 'confirmed', confirmed_ms = 25, next_attempt_ms = null where id = 'gr_cccccccccccccccccccc';
    raise exception 'a confirmation before the revoke was accepted';
  exception when check_violation then null; end;
  update agent_grants set idp_revoke = 'confirmed', confirmed_ms = 35, next_attempt_ms = null where id = 'gr_cccccccccccccccccccc';
  begin update agent_grants set idp_revoke = 'cancelled', confirmed_ms = null where id = 'gr_cccccccccccccccccccc';
    raise exception 'a confirmed revoke was taken back';
  exception when others then if sqlerrm not like 'a confirmed revoke is final%' then raise; end if; end;
  begin update agent_grants set confirmed_ms = 36 where id = 'gr_cccccccccccccccccccc';
    raise exception 'the time of a confirmation was moved';
  exception when others then if sqlerrm not like 'a confirmed revoke is final%' then raise; end if; end;

  -- The auth log is append-only. Its two exits: the erasure of a subject, and a row older than 90 days.
  insert into auth_events (kind, person_id, code, at_ms) values ('sign_in', 'per_aaaaaaaaaaaaaaaaaaaa', 'ok', now_ms);
  begin insert into auth_events (kind, code, at_ms) values ('bogus', 'ok', 1);
    raise exception 'an event kind that is not one of ours was accepted';
  exception when check_violation then null; end;
  begin insert into auth_events (kind, code, at_ms) values ('sign_in', 'Not A Code', 1);
    raise exception 'a code of the wrong shape was accepted';
  exception when check_violation then null; end;
  begin insert into auth_events (kind, person_id, code, at_ms) values ('sign_in', 'someone@example.com', 'ok', 1);
    raise exception 'an email in the person column was accepted';
  exception when check_violation then null; end;
  begin insert into auth_events (kind, code, subject, at_ms) values ('sign_in', 'ok', 'sub', 1);
    raise exception 'a subject on a kind that is not a refused sign-in was accepted';
  exception when check_violation then null; end;
  begin insert into auth_events (kind, code, subject, at_ms) values ('sign_in_refused', 'signup_closed', '', 1);
    raise exception 'an empty subject was accepted';
  exception when check_violation then null; end;
  begin update auth_events set code = 'changed' where kind = 'sign_in' and at_ms = now_ms;
    raise exception 'the code of an event was changed';
  exception when others then if sqlerrm not like 'auth events are append-only%' then raise; end if; end;
  begin update auth_events set at_ms = 1 where kind = 'sign_in' and at_ms = now_ms;
    raise exception 'the time of an event was changed';
  exception when others then if sqlerrm not like 'auth events are append-only%' then raise; end if; end;
  begin update auth_events set person_id = null where kind = 'sign_in' and at_ms = now_ms;
    raise exception 'the person of an event was taken away';
  exception when others then if sqlerrm not like 'auth events are append-only%' then raise; end if; end;
  begin delete from auth_events where kind = 'sign_in' and at_ms = now_ms;
    raise exception 'an event of today was deleted';
  exception when others then if sqlerrm not like 'auth events are append-only%' then raise; end if; end;
  begin truncate auth_events;
    raise exception 'the auth log was truncated';
  exception when others then if sqlerrm not like 'auth events are append-only%' then raise; end if; end;
  -- A refused sign-in is one row for a subject and a day, and the subject can be erased.
  insert into auth_events (kind, code, subject, at_ms) values ('sign_in_refused', 'signup_closed', 's1', 5);
  begin insert into auth_events (kind, code, subject, at_ms) values ('sign_in_refused', 'signup_closed', 's1', 6);
    raise exception 'a second refusal of one subject on one day was accepted';
  exception when unique_violation then null; end;
  insert into auth_events (kind, code, subject, at_ms) values ('sign_in_refused', 'signup_closed', 's1', day_ms + 6);
  insert into auth_events (kind, code, subject, at_ms) values ('sign_in_refused', 'signup_closed', 's2', 6);
  if (select day from auth_events where subject = 's1' and at_ms = day_ms + 6) <> 1 then raise exception 'the day of an event is its UTC day'; end if;
  begin update auth_events set subject = 'other' where subject = 's2';
    raise exception 'a subject was changed to another';
  exception when others then if sqlerrm not like 'auth events are append-only%' then raise; end if; end;
  begin update auth_events set subject = null, code = 'changed' where subject = 's2';
    raise exception 'an erasure that also changed the code was accepted';
  exception when others then if sqlerrm not like 'auth events are append-only%' then raise; end if; end;
  update auth_events set subject = null where subject = 's2';
  begin update auth_events set subject = null where kind = 'sign_in' and at_ms = now_ms;
    raise exception 'an update that erased nothing was accepted';
  exception when others then if sqlerrm not like 'auth events are append-only%' then raise; end if; end;
  -- Rows of 89 days stay, rows of 91 days go.
  insert into auth_events (kind, code, at_ms) values ('sign_out', 'ok', now_ms - 89 * day_ms);
  begin delete from auth_events where kind = 'sign_out' and at_ms = now_ms - 89 * day_ms;
    raise exception 'an event of 89 days was deleted';
  exception when others then if sqlerrm not like 'auth events are append-only%' then raise; end if; end;
  insert into auth_events (kind, code, at_ms) values ('sign_out', 'ok', now_ms - 91 * day_ms);
  delete from auth_events where kind = 'sign_out' and at_ms = now_ms - 91 * day_ms;
  if exists (select 1 from auth_events where at_ms = now_ms - 91 * day_ms) then raise exception 'an event of 91 days stayed'; end if;

  -- ADR-0022, slice 16a2: a call of a grant joins to the grant by its id, and the call log, like the auth log, is not a
  -- person's to take away: there is no foreign key, so the row stays when the grant goes with the person.
  insert into calls (at_ms, workspace_id, actor, grant_id, tool, file, risk, decision, outcome)
    values (1, 'ws_aaaaaaaaaaaaaaaaaaaa', 'agent:gr_cccccccccccccccccccc', 'gr_cccccccccccccccccccc', 'get_tree', 'f1', 'read', 'allow', 'ok');
  if (select g.label from calls c join agent_grants g on g.id = c.grant_id where c.grant_id = 'gr_cccccccccccccccccccc') <> 'c' then
    raise exception 'a call does not join to its grant';
  end if;

  -- Deleting a person removes their workspace, memberships, sessions and grants with them, and the auth log, which holds
  -- ids and codes only, is not theirs to take away.
  delete from people where id = 'per_aaaaaaaaaaaaaaaaaaaa';
  if not exists (select 1 from calls where grant_id = 'gr_cccccccccccccccccccc') then raise exception 'a call went with the grant it was made under'; end if;
  if exists (select 1 from memberships where person_id = 'per_aaaaaaaaaaaaaaaaaaaa')
     or exists (select 1 from workspaces where id = 'ws_aaaaaaaaaaaaaaaaaaaa')
     or exists (select 1 from sign_in_sessions where person_id = 'per_aaaaaaaaaaaaaaaaaaaa')
     or exists (select 1 from agent_grants where person_id = 'per_aaaaaaaaaaaaaaaaaaaa') then
    raise exception 'a person outlived their rows';
  end if;
  if not exists (select 1 from workspaces where id = 'ws_bbbbbbbbbbbbbbbbbbbb') then raise exception 'another person lost their workspace'; end if;
  if not exists (select 1 from auth_events where person_id = 'per_aaaaaaaaaaaaaaaaaaaa') then raise exception 'the auth log lost a row with the person'; end if;
end $$;
SQL
echo "[7/8] calls grant id (ADR-0022, slice 16a2): a call written before 0010 stays valid, reads as no grant, and is still append-only"
psql "$ADMIN_URL" -q -v ON_ERROR_STOP=1 -c "create database $DB_OLD"
for f in "${FILES[@]}"; do
  case "$f" in migrations/0010_*) break ;; esac
  psql "$OLD_URL" -q -v ON_ERROR_STOP=1 -f "$f" >/dev/null
done
psql "$OLD_URL" -q -v ON_ERROR_STOP=1 -c "
  insert into calls (at_ms, workspace_id, actor, tool, file, risk, decision, outcome)
    values (1, 'ws', 'agent:old', 'get_tree', 'f1', 'read', 'allow', 'ok')"
psql "$OLD_URL" -q -v ON_ERROR_STOP=1 -f migrations/0010_calls_grant.sql >/dev/null
psql "$OLD_URL" -q -v ON_ERROR_STOP=1 <<'SQL'
do $$
begin
  if (select count(*) from calls where actor = 'agent:old' and grant_id is null) <> 1 then
    raise exception 'a call from before 0010 did not stay, or has a grant id';
  end if;
  insert into calls (at_ms, workspace_id, actor, grant_id, tool, file, outcome)
    values (2, 'ws', 'agent:gr_abcdefghijklmnopqrst', 'gr_abcdefghijklmnopqrst', 'get_tree', 'f1', 'ok');
  begin update calls set grant_id = 'gr_abcdefghijklmnopqrst' where actor = 'agent:old';
    raise exception 'a grant id was put on a call from before 0010';
  exception when others then
    if sqlerrm not like 'calls are append-only%' then raise; end if;
  end;
end $$;
SQL
echo "[8/8] file titles and floors (ADR-0029): a file written before 0011 stays, has no title, takes one within its bounds, the delete of its row takes its ops and snapshots, and a row made again starts above the old head"
psql "$OLD_URL" -q -v ON_ERROR_STOP=1 -v v="$VERSION" <<'SQL'
insert into files (id, schema_version, workspace_id, name) values ('4:ws_1old', :v, 'ws_1', 'old');
insert into ops (file_id, seq, idempotency_key, actor, command, schema_version, bytes)
  values ('4:ws_1old', 1, 'k1', 'agent:a', '{"type":"removeNode","id":"n"}', :v, 30);
insert into snapshots (file_id, seq, state, schema_version) values ('4:ws_1old', 1, '{}', :v);
SQL
psql "$OLD_URL" -q -v ON_ERROR_STOP=1 -f migrations/0011_file_title.sql >/dev/null
psql "$OLD_URL" -q -v ON_ERROR_STOP=1 -v v="$VERSION" <<'SQL'
do $$
begin
  if (select count(*) from files where id = '4:ws_1old' and title is null) <> 1 then
    raise exception 'a file from before 0011 did not stay, or has a title';
  end if;
  if (select count(*) from ops where file_id = '4:ws_1old') <> 1 then raise exception 'an op from before 0011 was lost'; end if;
  if not exists (select 1 from pg_indexes where tablename = 'files' and indexname = 'files_listing') then
    raise exception 'the listing index is missing';
  end if;
  -- A title within its bounds is kept as written, and a title can be cleared again.
  update files set title = repeat('e', 128) where id = '4:ws_1old';
  update files set title = repeat(chr(233), 128) where id = '4:ws_1old';
  update files set title = repeat(chr(128512), 128) where id = '4:ws_1old';
  update files set title = null where id = '4:ws_1old';
  begin update files set title = '' where id = '4:ws_1old';
    raise exception 'an empty title was stored';
  exception when check_violation then null; end;
  begin update files set title = repeat('e', 129) where id = '4:ws_1old';
    raise exception 'a title of 129 characters was stored';
  exception when check_violation then null; end;
  -- A title is a column of the file and no part of the log: ops are still append-only.
  begin update ops set actor = 'agent:b' where file_id = '4:ws_1old';
    raise exception 'an op was changed';
  exception when others then
    if sqlerrm not like 'ops are append-only%' then raise; end if;
  end;
  -- The delete of a file's row is what a file delete does: its ops and snapshots go with it.
  delete from files where id = '4:ws_1old';
  if exists (select 1 from ops where file_id = '4:ws_1old') or exists (select 1 from snapshots where file_id = '4:ws_1old') then
    raise exception 'the ops or snapshots of a deleted file stayed';
  end if;
end $$;
SQL
# A file made again under a deleted id continues the numbers (ADR-0029): the delete of a row with ops records a floor one
# above its head, a row made again starts its counter there, and a row that never had an op leaves no floor.
psql "$OLD_URL" -q -v ON_ERROR_STOP=1 -v v="$VERSION" <<'SQL'
select set_config('mf.v', :'v', false) as _ \gset
do $$
begin
  insert into files (id, schema_version, workspace_id, name, seq) values ('4:ws_1gen', current_setting('mf.v')::int, 'ws_1', 'gen', 3);
  insert into files (id, schema_version, workspace_id, name) values ('4:ws_1none', current_setting('mf.v')::int, 'ws_1', 'none');
  delete from files where id in ('4:ws_1gen', '4:ws_1none');
  if (select seq_floor from file_seq_floors where file_id = '4:ws_1gen') is distinct from 4 then
    raise exception 'the floor of a file with head 3 is not 4';
  end if;
  if exists (select 1 from file_seq_floors where file_id = '4:ws_1none') then
    raise exception 'a file with no ops left a floor';
  end if;
  -- A row made again starts at the floor (never below it), whatever it says, and may start above it.
  insert into files (id, schema_version, workspace_id, name) values ('4:ws_1gen', current_setting('mf.v')::int, 'ws_1', 'gen');
  if (select seq from files where id = '4:ws_1gen') <> 4 then raise exception 'a file made again did not start at its floor'; end if;
  insert into files (id, schema_version, workspace_id, name) values ('4:ws_1none', current_setting('mf.v')::int, 'ws_1', 'none');
  if (select seq from files where id = '4:ws_1none') <> 0 then raise exception 'a file with no floor did not start at 0'; end if;
  -- A third generation climbs, and the floor never goes down.
  update files set seq = 9 where id = '4:ws_1gen';
  delete from files where id = '4:ws_1gen';
  if (select seq_floor from file_seq_floors where file_id = '4:ws_1gen') <> 10 then raise exception 'the floor did not climb to 10'; end if;
  insert into files (id, schema_version, workspace_id, name, seq) values ('4:ws_1gen', current_setting('mf.v')::int, 'ws_1', 'gen', 2);
  delete from files where id = '4:ws_1gen';
  if (select seq_floor from file_seq_floors where file_id = '4:ws_1gen') <> 11 then
    raise exception 'a file made again below its floor lowered it, or did not start at it';
  end if;
  begin insert into file_seq_floors (file_id, seq_floor) values ('4:ws_1zero', 0);
    raise exception 'a floor of 0 was stored';
  exception when check_violation then null; end;
end $$;
SQL
echo "OK: migrations apply from an empty database and hold the schema contract"
