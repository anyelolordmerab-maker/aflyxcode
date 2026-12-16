CREATE TABLE IF NOT EXISTS `aflyx_local_workflow` (
  `id` text PRIMARY KEY,
  `spec` text NOT NULL,
  `approved` integer DEFAULT 0 NOT NULL,
  `enabled` integer DEFAULT 0 NOT NULL,
  `next_run_at` integer DEFAULT 0 NOT NULL,
  `trigger_state` text,
  `time_created` integer NOT NULL,
  `time_updated` integer NOT NULL
);
CREATE INDEX IF NOT EXISTS `aflyx_local_workflow_due_idx` ON `aflyx_local_workflow` (`enabled`,`approved`,`next_run_at`);
CREATE TABLE IF NOT EXISTS `aflyx_local_workflow_run` (
  `id` text PRIMARY KEY,
  `workflow_id` text NOT NULL,
  `started_at` integer NOT NULL,
  `finished_at` integer,
  `success` integer,
  `result_json` text,
  `error` text,
  FOREIGN KEY(`workflow_id`) REFERENCES `aflyx_local_workflow`(`id`) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS `aflyx_local_workflow_run_idx` ON `aflyx_local_workflow_run` (`workflow_id`,`started_at` DESC);
CREATE TABLE IF NOT EXISTS `aflyx_task` (
  `id` text PRIMARY KEY,
  `project_id` text NOT NULL,
  `title` text NOT NULL,
  `description` text DEFAULT '' NOT NULL,
  `state` text DEFAULT 'pending' NOT NULL,
  `priority` integer DEFAULT 0 NOT NULL,
  `worker_id` text,
  `attempts` integer DEFAULT 0 NOT NULL,
  `max_attempts` integer DEFAULT 3 NOT NULL,
  `budget_usd` real DEFAULT 0 NOT NULL,
  `output` text,
  `error` text,
  `lease_until` integer,
  `next_run_at` integer DEFAULT 0 NOT NULL,
  `time_created` integer NOT NULL,
  `time_updated` integer NOT NULL
);
CREATE INDEX IF NOT EXISTS `aflyx_task_ready_idx` ON `aflyx_task` (`state`,`next_run_at`,`priority` DESC,`time_created`);
CREATE TABLE IF NOT EXISTS `aflyx_task_dependency` (
  `task_id` text NOT NULL,
  `depends_on` text NOT NULL,
  PRIMARY KEY(`task_id`,`depends_on`),
  FOREIGN KEY(`task_id`) REFERENCES `aflyx_task`(`id`) ON DELETE CASCADE,
  FOREIGN KEY(`depends_on`) REFERENCES `aflyx_task`(`id`) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS `aflyx_memory` (
  `id` text PRIMARY KEY,
  `scope` text NOT NULL,
  `scope_id` text NOT NULL,
  `kind` text NOT NULL,
  `content` text NOT NULL,
  `source` text NOT NULL,
  `confidence` real DEFAULT 1 NOT NULL,
  `time_created` integer NOT NULL,
  `expires_at` integer,
  `superseded_by` text,
  `forgotten_at` integer
);
CREATE INDEX IF NOT EXISTS `aflyx_memory_scope_idx` ON `aflyx_memory` (`scope`,`scope_id`,`time_created` DESC);
CREATE INDEX IF NOT EXISTS `aflyx_memory_expiry_idx` ON `aflyx_memory` (`expires_at`);
CREATE VIRTUAL TABLE IF NOT EXISTS `aflyx_memory_fts` USING fts5(`content`,`scope`,`scope_id`,content='aflyx_memory',content_rowid='rowid');
CREATE TRIGGER IF NOT EXISTS `aflyx_memory_fts_insert` AFTER INSERT ON `aflyx_memory` BEGIN
  INSERT INTO `aflyx_memory_fts`(rowid,`content`,`scope`,`scope_id`) VALUES(new.rowid,new.content,new.scope,new.scope_id);
END;
CREATE TRIGGER IF NOT EXISTS `aflyx_memory_fts_delete` AFTER DELETE ON `aflyx_memory` BEGIN
  INSERT INTO `aflyx_memory_fts`(`aflyx_memory_fts`,rowid,`content`,`scope`,`scope_id`) VALUES('delete',old.rowid,old.content,old.scope,old.scope_id);
END;
CREATE TRIGGER IF NOT EXISTS `aflyx_memory_fts_update` AFTER UPDATE ON `aflyx_memory` BEGIN
  INSERT INTO `aflyx_memory_fts`(`aflyx_memory_fts`,rowid,`content`,`scope`,`scope_id`) VALUES('delete',old.rowid,old.content,old.scope,old.scope_id);
  INSERT INTO `aflyx_memory_fts`(rowid,`content`,`scope`,`scope_id`) VALUES(new.rowid,new.content,new.scope,new.scope_id);
END;
