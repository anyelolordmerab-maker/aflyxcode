CREATE TABLE `account_state` (
          `id` integer PRIMARY KEY,
          `active_account_id` text,
          `active_org_id` text,
          CONSTRAINT `fk_account_state_active_account_id_account_id_fk` FOREIGN KEY (`active_account_id`) REFERENCES `account`(`id`) ON DELETE SET NULL
        );
CREATE TABLE `account` (
          `id` text PRIMARY KEY,
          `email` text NOT NULL,
          `url` text NOT NULL,
          `access_token` text NOT NULL,
          `refresh_token` text NOT NULL,
          `token_expiry` integer,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL
        );
CREATE TABLE `control_account` (
          `email` text NOT NULL,
          `url` text NOT NULL,
          `access_token` text NOT NULL,
          `refresh_token` text NOT NULL,
          `token_expiry` integer,
          `active` integer NOT NULL,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL,
          CONSTRAINT `control_account_pk` PRIMARY KEY(`email`, `url`)
        );
CREATE TABLE `artifact` (
          `id` text PRIMARY KEY,
          `project_id` text NOT NULL,
          `session_id` text,
          `directory` text NOT NULL,
          `provider` text NOT NULL,
          `title` text NOT NULL,
          `entry` text NOT NULL,
          `url` text NOT NULL,
          `visibility` text,
          `destination` text,
          `manifest` text DEFAULT '{"spa":false,"bindings":[],"crons":[]}' NOT NULL,
          `receipt` text,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL
        );
CREATE TABLE `automation` (
          `id` text PRIMARY KEY,
          `project_id` text NOT NULL,
          `session_id` text,
          `directory` text NOT NULL,
          `name` text NOT NULL,
          `trigger` text NOT NULL,
          `tz` text NOT NULL,
          `action` text NOT NULL,
          `status` text DEFAULT 'active' NOT NULL,
          `next_due_at` integer,
          `expires_at` integer,
          `run_count` integer DEFAULT 0 NOT NULL,
          `failures` integer DEFAULT 0 NOT NULL,
          `last_run_at` integer,
          `last_message_id` text,
          `last_outcome` text,
          `last_output` text,
          `retry_at` integer,
          `state` text,
          `event_position` text,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL
        );
CREATE TABLE `blob_v2` (
          `id` text PRIMARY KEY,
          `session_id` text,
          `hash` text NOT NULL,
          `mime` text NOT NULL,
          `bytes` integer NOT NULL,
          `name` text,
          `width` integer,
          `height` integer,
          `duration_ms` integer,
          `metadata` text,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL
        );
CREATE TABLE `codemode_repl_blob_ref` (
          `session_id` text NOT NULL,
          `hash` text NOT NULL,
          CONSTRAINT `codemode_repl_blob_ref_pk` PRIMARY KEY(`session_id`, `hash`),
          CONSTRAINT `fk_codemode_repl_blob_ref_session_id_session_v2_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session_v2`(`id`) ON DELETE CASCADE
        );
CREATE TABLE `codemode_repl_blob` (
          `hash` text PRIMARY KEY,
          `bytes` integer NOT NULL,
          `data` blob NOT NULL
        );
CREATE TABLE `codemode_repl_session` (
          `session_id` text PRIMARY KEY,
          `visible_seq` integer NOT NULL,
          `root_blob` blob NOT NULL,
          `bytes` integer NOT NULL,
          `metadata` text,
          `time_updated` integer NOT NULL,
          CONSTRAINT `fk_codemode_repl_session_session_id_session_v2_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session_v2`(`id`) ON DELETE CASCADE
        );
CREATE TABLE `credential` (
          `id` text PRIMARY KEY,
          `integration_id` text,
          `label` text NOT NULL,
          `value` text NOT NULL,
          `connector_id` text,
          `method_id` text,
          `active` integer,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL
        );
CREATE TABLE `event_sequence` (
          `aggregate_id` text PRIMARY KEY,
          `seq` integer NOT NULL,
          `owner_id` text
        );
CREATE TABLE `event` (
          `id` text PRIMARY KEY,
          `aggregate_id` text NOT NULL,
          `seq` integer NOT NULL,
          `created` integer DEFAULT 0 NOT NULL,
          `type` text NOT NULL,
          `data` text NOT NULL,
          CONSTRAINT `fk_event_aggregate_id_event_sequence_aggregate_id_fk` FOREIGN KEY (`aggregate_id`) REFERENCES `event_sequence`(`aggregate_id`) ON DELETE CASCADE
        );
CREATE TABLE `job` (
          `notification_id` text PRIMARY KEY,
          `id` text NOT NULL,
          `session_id` text NOT NULL,
          `child_session_id` text,
          `kind` text NOT NULL,
          `title` text,
          `status` text NOT NULL,
          `output` text,
          `error` text,
          `recovery` text NOT NULL,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL
        );
CREATE TABLE `kv` (
          `key` text PRIMARY KEY,
          `value` text NOT NULL,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL
        );
CREATE TABLE `machine` (
          `id` text PRIMARY KEY,
          `key` text,
          `time_created` integer NOT NULL
        );
CREATE TABLE `permission` (
          `id` text PRIMARY KEY,
          `project_id` text NOT NULL,
          `action` text NOT NULL,
          `resource` text NOT NULL,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL,
          CONSTRAINT `fk_permission_project_id_project_id_fk` FOREIGN KEY (`project_id`) REFERENCES `project`(`id`) ON DELETE CASCADE
        );
CREATE TABLE `project_directory` (
          `project_id` text NOT NULL,
          `directory` text NOT NULL,
          `type` text,
          `strategy` text,
          `time_created` integer NOT NULL,
          CONSTRAINT `project_directory_pk` PRIMARY KEY(`project_id`, `directory`),
          CONSTRAINT `fk_project_directory_project_id_project_id_fk` FOREIGN KEY (`project_id`) REFERENCES `project`(`id`) ON DELETE CASCADE
        );
CREATE TABLE `project` (
          `id` text PRIMARY KEY,
          `worktree` text NOT NULL,
          `vcs` text,
          `name` text,
          `icon_url` text,
          `icon_url_override` text,
          `icon_color` text,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL,
          `time_initialized` integer,
          `time_active` integer DEFAULT 0 NOT NULL,
          `time_archived` integer,
          `sandboxes` text NOT NULL,
          `commands` text
        );
CREATE TABLE `blob_ref` (
          `session_id` text NOT NULL,
          `message_id` text NOT NULL,
          `hash` text NOT NULL,
          `seq` integer NOT NULL,
          CONSTRAINT `blob_ref_pk` PRIMARY KEY(`session_id`, `message_id`, `hash`),
          CONSTRAINT `fk_blob_ref_session_id_session_v2_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session_v2`(`id`) ON DELETE CASCADE,
          CONSTRAINT `fk_blob_ref_hash_blob_hash_fk` FOREIGN KEY (`hash`) REFERENCES `blob`(`hash`) ON DELETE CASCADE
        );
CREATE TABLE `blob` (
          `hash` text PRIMARY KEY,
          `mime` text NOT NULL,
          `bytes` integer NOT NULL,
          `width` integer,
          `height` integer,
          `data` blob NOT NULL,
          `time_created` integer NOT NULL
        );
CREATE TABLE `instruction_blob` (
          `hash` text PRIMARY KEY,
          `value` text
        );
CREATE TABLE `instruction_entry` (
          `session_id` text NOT NULL,
          `key` text NOT NULL,
          `value` text,
          `removed` integer DEFAULT false NOT NULL,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL,
          CONSTRAINT `instruction_entry_pk` PRIMARY KEY(`session_id`, `key`),
          CONSTRAINT `fk_instruction_entry_session_id_session_v2_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session_v2`(`id`) ON DELETE CASCADE
        );
CREATE TABLE `instruction_state` (
          `session_id` text PRIMARY KEY,
          `epoch_start` integer NOT NULL,
          `through_seq` integer NOT NULL,
          `initial_values` text NOT NULL,
          `current_values` text NOT NULL,
          CONSTRAINT `fk_instruction_state_session_id_session_v2_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session_v2`(`id`) ON DELETE CASCADE
        );
CREATE TABLE `session_inbox` (
          `id` text PRIMARY KEY,
          `session_id` text NOT NULL,
          `type` text NOT NULL,
          `payload` text NOT NULL,
          `delivery` text NOT NULL,
          `wake_on_restart` integer DEFAULT false NOT NULL,
          `enqueued_seq` integer NOT NULL,
          `time_created` integer NOT NULL,
          CONSTRAINT `fk_session_inbox_session_id_session_v2_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session_v2`(`id`) ON DELETE CASCADE
        );
CREATE TABLE `session_message` (
          `id` text PRIMARY KEY,
          `session_id` text NOT NULL,
          `type` text NOT NULL,
          `seq` integer NOT NULL,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL,
          `data` text NOT NULL,
          CONSTRAINT `fk_session_message_session_id_session_v2_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session_v2`(`id`) ON DELETE CASCADE
        );
CREATE TABLE `session_part` (
          `message_id` text NOT NULL,
          `session_id` text NOT NULL,
          `ordinal` integer NOT NULL,
          `type` text NOT NULL,
          `call_id` text,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL,
          `data` text NOT NULL,
          CONSTRAINT `session_part_pk` PRIMARY KEY(`message_id`, `ordinal`),
          CONSTRAINT `fk_session_part_message_id_session_message_id_fk` FOREIGN KEY (`message_id`) REFERENCES `session_message`(`id`) ON DELETE CASCADE,
          CONSTRAINT `fk_session_part_session_id_session_v2_id_fk` FOREIGN KEY (`session_id`) REFERENCES `session_v2`(`id`) ON DELETE CASCADE
        );
CREATE TABLE `session_v2` (
          `id` text PRIMARY KEY,
          `project_id` text NOT NULL,
          `workspace_id` text,
          `parent_id` text,
          `fork_session_id` text,
          `fork_boundary` text,
          `slug` text NOT NULL,
          `directory` text NOT NULL,
          `path` text,
          `title` text,
          `version` text NOT NULL,
          `share_url` text,
          `summary_additions` integer,
          `summary_deletions` integer,
          `summary_files` integer,
          `summary_diffs` text,
          `metadata` text,
          `cost` real DEFAULT 0 NOT NULL,
          `tokens_input` integer DEFAULT 0 NOT NULL,
          `tokens_output` integer DEFAULT 0 NOT NULL,
          `tokens_reasoning` integer DEFAULT 0 NOT NULL,
          `tokens_cache_read` integer DEFAULT 0 NOT NULL,
          `tokens_cache_write` integer DEFAULT 0 NOT NULL,
          `revert` text,
          `permission` text,
          `agent` text,
          `model` text,
          `time_created` integer NOT NULL,
          `time_updated` integer NOT NULL,
          `time_busy` integer,
          `time_idle` integer,
          `time_viewed` integer,
          `idle_outcome` text,
          `time_compacting` integer,
          `time_archived` integer,
          `time_suspended` integer,
          `resume_attempts` integer DEFAULT 0 NOT NULL,
          CONSTRAINT `fk_session_v2_project_id_project_id_fk` FOREIGN KEY (`project_id`) REFERENCES `project`(`id`) ON DELETE CASCADE
        );
CREATE TABLE `space` (
          `space` text NOT NULL,
          `key` text NOT NULL,
          `value` text,
          `revision` integer NOT NULL,
          CONSTRAINT `space_pk` PRIMARY KEY(`space`, `key`)
        );
CREATE TABLE `workspace` (
          `id` text PRIMARY KEY,
          `provider` text NOT NULL,
          `binding` text,
          `created_at` integer NOT NULL,
          `last_used_at` integer NOT NULL
        );
CREATE TABLE `worktree` (
          `project_id` text NOT NULL,
          `directory` text NOT NULL,
          `strategy` text,
          `time_created` integer NOT NULL,
          CONSTRAINT `worktree_pk` PRIMARY KEY(`project_id`, `directory`),
          CONSTRAINT `fk_worktree_project_id_project_id_fk` FOREIGN KEY (`project_id`) REFERENCES `project`(`id`) ON DELETE CASCADE
        );
CREATE INDEX `artifact_project_idx` ON `artifact` (`project_id`,`time_updated`);
CREATE INDEX `artifact_session_idx` ON `artifact` (`session_id`);
CREATE INDEX `automation_project_idx` ON `automation` (`project_id`);
CREATE INDEX `automation_session_idx` ON `automation` (`session_id`);
CREATE INDEX `automation_active_idx` ON `automation` (`next_due_at`) WHERE "automation"."status" = 'active';
CREATE INDEX `blob_v2_hash_idx` ON `blob_v2` (`hash`);
CREATE INDEX `blob_v2_session_idx` ON `blob_v2` (`session_id`,`time_created`) WHERE "blob_v2"."session_id" is not null;
CREATE INDEX `codemode_repl_blob_ref_hash_idx` ON `codemode_repl_blob_ref` (`hash`);
CREATE UNIQUE INDEX `event_aggregate_seq_idx` ON `event` (`aggregate_id`,`seq`);
CREATE INDEX `event_aggregate_type_seq_idx` ON `event` (`aggregate_id`,`type`,`seq`);
CREATE INDEX `job_session_idx` ON `job` (`session_id`);
CREATE INDEX `job_child_session_idx` ON `job` (`child_session_id`);
CREATE INDEX `job_id_idx` ON `job` (`id`);
CREATE UNIQUE INDEX `machine_key_idx` ON `machine` (`key`);
CREATE UNIQUE INDEX `permission_project_action_resource_idx` ON `permission` (`project_id`,`action`,`resource`);
CREATE INDEX `blob_ref_hash_idx` ON `blob_ref` (`hash`);
CREATE INDEX `blob_ref_session_seq_idx` ON `blob_ref` (`session_id`,`seq`);
CREATE INDEX `session_inbox_session_delivery_seq_idx` ON `session_inbox` (`session_id`,`delivery`,`enqueued_seq`);
CREATE UNIQUE INDEX `session_inbox_session_enqueued_seq_idx` ON `session_inbox` (`session_id`,`enqueued_seq`);
CREATE UNIQUE INDEX `session_message_session_seq_idx` ON `session_message` (`session_id`,`seq`);
CREATE INDEX `session_message_session_type_seq_idx` ON `session_message` (`session_id`,`type`,`seq`);
CREATE INDEX `session_message_session_time_created_id_idx` ON `session_message` (`session_id`,`time_created`,`id`);
CREATE INDEX `session_message_time_created_idx` ON `session_message` (`time_created`);
CREATE INDEX `session_part_session_message_idx` ON `session_part` (`session_id`,`message_id`,`ordinal`);
CREATE INDEX `session_v2_project_idx` ON `session_v2` (`project_id`);
CREATE INDEX `session_v2_workspace_idx` ON `session_v2` (`workspace_id`);
CREATE INDEX `session_v2_parent_time_updated_idx` ON `session_v2` (`parent_id`,`time_updated`);
CREATE INDEX `session_v2_time_suspended_idx` ON `session_v2` (`time_suspended`) WHERE "session_v2"."time_suspended" is not null;
CREATE INDEX `space_revision_idx` ON `space` (`space`,`revision`);
CREATE INDEX `space_live_idx` ON `space` (`space`,`revision`) WHERE "space"."value" is not null;
CREATE INDEX `space_tombstone_idx` ON `space` (`space`,`revision`,`value`) WHERE "space"."value" is null;
CREATE TABLE IF NOT EXISTS `aflyx_local_workflow` (
  `id` text PRIMARY KEY,
  `spec` text NOT NULL,
  `approved` integer DEFAULT 0 NOT NULL,
  `enabled` integer DEFAULT 0 NOT NULL,
  `next_run_at` integer DEFAULT 0 NOT NULL,
  `trigger_state` text,
  `time_created` integer NOT NULL,
  `time_updated` integer NOT NULL,
  `directory` text DEFAULT '' NOT NULL,
  `revision` integer DEFAULT 0 NOT NULL,
  `graph_json` text DEFAULT '' NOT NULL,
  `approved_revision` integer DEFAULT 0 NOT NULL,
  `secret_refs` text DEFAULT '[]' NOT NULL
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
  `forgotten_at` integer,
  `content_hash` text DEFAULT '' NOT NULL,
  `embedding` blob,
  `embedding_model` text DEFAULT '' NOT NULL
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

CREATE TABLE IF NOT EXISTS `aflyx_workflow_version` (
  `id` text PRIMARY KEY,
  `workflow_id` text NOT NULL,
  `revision` integer NOT NULL,
  `spec` text NOT NULL,
  `secret_refs` text DEFAULT '' NOT NULL,
  `graph_json` text DEFAULT '' NOT NULL,
  `spec_hash` text NOT NULL,
  `created_at` integer NOT NULL,
  FOREIGN KEY(`workflow_id`) REFERENCES `aflyx_local_workflow`(`id`) ON DELETE CASCADE,
  UNIQUE(`workflow_id`, `revision`)
);
CREATE INDEX IF NOT EXISTS `aflyx_workflow_version_idx` ON `aflyx_workflow_version` (`workflow_id`, `revision` DESC);
CREATE TABLE IF NOT EXISTS `aflyx_workflow_node_run` (
  `id` text PRIMARY KEY,
  `run_id` text NOT NULL,
  `workflow_id` text NOT NULL,
  `node_id` text NOT NULL,
  `node_path` text NOT NULL,
  `node_kind` text NOT NULL,
  `status` text NOT NULL,
  `attempt` integer DEFAULT 1 NOT NULL,
  `input_json` text,
  `output_json` text,
  `error` text,
  `started_at` integer NOT NULL,
  `finished_at` integer,
  `elapsed_ms` integer,
  FOREIGN KEY(`run_id`) REFERENCES `aflyx_local_workflow_run`(`id`) ON DELETE CASCADE,
  UNIQUE(`run_id`, `node_path`)
);
CREATE INDEX IF NOT EXISTS `aflyx_workflow_node_run_idx` ON `aflyx_workflow_node_run` (`run_id`, `started_at`);
CREATE INDEX IF NOT EXISTS `aflyx_workflow_node_run_status_idx` ON `aflyx_workflow_node_run` (`run_id`, `status`);
CREATE TABLE IF NOT EXISTS `aflyx_approval` (
  `id` text PRIMARY KEY,
  `workflow_id` text NOT NULL,
  `run_id` text NOT NULL,
  `revision` integer NOT NULL,
  `node_id` text NOT NULL,
  `node_path` text NOT NULL,
  `message` text NOT NULL,
  `risk` text DEFAULT 'normal' NOT NULL,
  `status` text DEFAULT 'pending' NOT NULL CHECK(`status` IN ('pending','approved','denied','expired','cancelled')),
  `reason` text,
  `requested_at` integer NOT NULL,
  `decided_at` integer,
  `decided_by` text,
  FOREIGN KEY(`workflow_id`) REFERENCES `aflyx_local_workflow`(`id`) ON DELETE CASCADE,
  FOREIGN KEY(`run_id`) REFERENCES `aflyx_local_workflow_run`(`id`) ON DELETE CASCADE,
  UNIQUE(`run_id`, `node_path`)
);
CREATE INDEX IF NOT EXISTS `aflyx_approval_pending_idx` ON `aflyx_approval` (`status`, `requested_at` DESC);
CREATE INDEX IF NOT EXISTS `aflyx_approval_workflow_idx` ON `aflyx_approval` (`workflow_id`, `requested_at` DESC);
CREATE TABLE IF NOT EXISTS `aflyx_workflow_checkpoint` (
  `run_id` text PRIMARY KEY,
  `workflow_id` text NOT NULL,
  `revision` integer NOT NULL,
  `node_id` text NOT NULL,
  `node_path` text NOT NULL,
  `context_json` text NOT NULL,
  `session_id` text,
  `directory` text NOT NULL,
  `created_at` integer NOT NULL,
  `updated_at` integer NOT NULL,
  FOREIGN KEY(`run_id`) REFERENCES `aflyx_local_workflow_run`(`id`) ON DELETE CASCADE,
  FOREIGN KEY(`workflow_id`) REFERENCES `aflyx_local_workflow`(`id`) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS `aflyx_memory_hash` (
  `memory_id` text NOT NULL,
  `model` text NOT NULL,
  `content_hash` text NOT NULL,
  `dim` integer NOT NULL,
  `embedding` blob NOT NULL,
  `updated_at` integer NOT NULL,
  PRIMARY KEY(`memory_id`, `model`),
  FOREIGN KEY(`memory_id`) REFERENCES `aflyx_memory`(`id`) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS `aflyx_memory_hash_model_idx` ON `aflyx_memory_hash` (`model`, `updated_at` DESC);
CREATE TABLE IF NOT EXISTS `aflyx_workflow_webhook` (
  `workflow_id` text PRIMARY KEY,
  `token_hash` text UNIQUE NOT NULL,
  `path` text DEFAULT '' NOT NULL,
  `created_at` integer NOT NULL,
  `last_used_at` integer,
  `trigger_count` integer DEFAULT 0 NOT NULL,
  FOREIGN KEY(`workflow_id`) REFERENCES `aflyx_local_workflow`(`id`) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS `aflyx_workflow_trigger_event` (
  `id` text PRIMARY KEY,
  `workflow_id` text NOT NULL,
  `kind` text NOT NULL,
  `fingerprint` text NOT NULL,
  `payload_json` text,
  `fired_at` integer NOT NULL,
  FOREIGN KEY(`workflow_id`) REFERENCES `aflyx_local_workflow`(`id`) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS `aflyx_workflow_trigger_event_idx` ON `aflyx_workflow_trigger_event` (`workflow_id`, `fired_at` DESC);
CREATE TABLE IF NOT EXISTS aflyx_policy_audit (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    directory TEXT NOT NULL,
    path TEXT NOT NULL,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    source TEXT NOT NULL,
    before_json TEXT,
    after_json TEXT,
    diff_json TEXT NOT NULL DEFAULT '[]',
    integrity_before TEXT NOT NULL DEFAULT '',
    integrity_after TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS aflyx_policy_audit_directory_created_idx
    ON aflyx_policy_audit(directory, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS aflyx_policy_audit_actor_created_idx
    ON aflyx_policy_audit(actor, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS aflyx_policy_audit_action_created_idx
    ON aflyx_policy_audit(action, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS aflyx_policy_audit_created_idx
    ON aflyx_policy_audit(created_at DESC, id DESC);

 
-- Keep fresh databases in sync with the latest workflow lease migration.
CREATE TABLE IF NOT EXISTS aflyx_workflow_run_lease (
    workflow_id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL UNIQUE,
    state TEXT NOT NULL CHECK (state IN ('created', 'running', 'waiting_approval')),
    heartbeat_at INTEGER NOT NULL,
    FOREIGN KEY (workflow_id) REFERENCES aflyx_local_workflow(id) ON DELETE CASCADE,
    FOREIGN KEY (run_id) REFERENCES aflyx_local_workflow_run(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS aflyx_workflow_run_lease_heartbeat_idx
    ON aflyx_workflow_run_lease(state, heartbeat_at);
