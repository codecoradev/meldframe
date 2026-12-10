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
