-- ADR-0029: a file has a title beside its id, and a workspace lists its files.
--
-- `files` already holds one row per file (the room key as `id`, the workspace and the name as columns since 0003, the
-- counter `seq`, `created_at`), made by the first op or by `POST /v1/files`, so the list is read from it and no row is
-- written for the files that exist today. The only new fact is the title: text shown beside the id, nullable (null
-- shows the id), changed by a rename and never part of the key. The server refuses a bad title before it is stored
-- (`files_store::Title`); the check here is the bound of one row, in characters as the rule counts them.
--
-- The index keeps the listing of a workspace in step with its order, newest first (a workspace holds at most 500 files,
-- so the adapter sorts what it reads by the creation time in milliseconds and then the id in byte order).
--
-- Nothing here changes a row or locks it for long (a nullable column with no default is a catalogue change), so a
-- database at 0010 migrates with the files it has. `ops` keeps its append-only guard (it forbids UPDATE only); a
-- file's delete is the cascade of the foreign keys that 0001, 0007 and 0008 declared, plus the critique lists of
-- 0006, which have no foreign key and which the adapter removes in the same transaction.

alter table files
  add column title text check (title is null or (char_length(title) between 1 and 128 and octet_length(title) <= 512));

create index files_listing on files (workspace_id, created_at desc, id desc);

-- A file that is deleted and made again must not repeat a number of the file that went (ADR-0029): a client that holds
-- number 3 of the old file would otherwise take op 4 of the new one for its next op, and an `if_seq` read from the old
-- file would pass against the new one. The delete records one above the old head in `file_seq_floors`, and a row made
-- again under the same id starts its counter there (the first op is then one above the floor). Both are triggers, so every
-- path that deletes or inserts a `files` row, in the adapter or by hand, keeps the rule. A file that never had an op
-- leaves no floor, because nothing of it could be replayed. One small row is kept for each name that was deleted with
-- ops in it; it is never removed (the next row of that name needs it for as long as the name can come back).
--
-- Growth: one row of a text id and a number for each name that was deleted with ops, raised and not added to when the
-- name is deleted again. The rate is bounded by what a workspace may do: at most 500 files, and a create, a rename and a
-- first op each count against the minute budget of the workspace. A row older than N days is NOT safe to delete: a client
-- that was offline for longer than N days could still reconnect with a number of the old file, and without the floor the
-- name made again would number from 1 and replay onto it. No retention is written; if the table ever matters, the
-- answer is a decision about reserving names, not a clean-up.
--
-- What the triggers do not do: `files_start_at_seq_floor` reads the committed `file_seq_floors`, so it does not see a
-- floor that another transaction has written and not committed. The guarantee is therefore single-process under the
-- server's lock (the one lock under which the adapter deletes and inserts), the way the other counters of the store are.
-- A second process, or a path that deletes and inserts the same id in two concurrent transactions outside that lock,
-- could start a made-again row at 0. A transaction advisory lock on the id taken by both triggers would close that; it
-- is a follow-up and is not written.
--
-- This file was amended before it merged (the floor; then these comments), and sqlx checksums the whole file, comments
-- included. A development database that applied an earlier form of 0011 (the first revision of this branch, or the one
-- with the floor and the shorter comment) fails the checksum when the server connects and must be recreated. Nothing
-- shipped it, so no other database has it.
create table file_seq_floors (
  file_id   text primary key,
  seq_floor bigint not null check (seq_floor > 0)
);

create function files_keep_seq_floor() returns trigger as $$
begin
  if old.seq > 0 then
    insert into file_seq_floors (file_id, seq_floor) values (old.id, old.seq + 1)
      on conflict (file_id) do update set seq_floor = greatest(file_seq_floors.seq_floor, excluded.seq_floor);
  end if;
  return old;
end;
$$ language plpgsql;

create trigger files_keep_seq_floor before delete on files
  for each row execute function files_keep_seq_floor();

create function files_start_at_seq_floor() returns trigger as $$
begin
  new.seq := greatest(new.seq, coalesce((select seq_floor from file_seq_floors where file_id = new.id), 0));
  return new;
end;
$$ language plpgsql;

create trigger files_start_at_seq_floor before insert on files
  for each row execute function files_start_at_seq_floor();
