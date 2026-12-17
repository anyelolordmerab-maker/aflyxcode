-- Workspace binding for durable workflows so scheduled triggers run in a stable
-- project directory. Existing rows keep an empty directory and are skipped by the
-- scheduler until recreated/imported with a directory.
ALTER TABLE aflyx_local_workflow ADD COLUMN directory TEXT NOT NULL DEFAULT '';
