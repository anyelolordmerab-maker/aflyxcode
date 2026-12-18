ALTER TABLE `aflyx_local_workflow` ADD COLUMN `revision` integer DEFAULT 0 NOT NULL;
ALTER TABLE `aflyx_local_workflow` ADD COLUMN `graph_json` text DEFAULT '' NOT NULL;
ALTER TABLE `aflyx_local_workflow` ADD COLUMN `approved_revision` integer DEFAULT 0 NOT NULL;
ALTER TABLE `aflyx_local_workflow` ADD COLUMN `secret_refs` text DEFAULT '[]' NOT NULL;

ALTER TABLE `aflyx_memory` ADD COLUMN `content_hash` text DEFAULT '' NOT NULL;
ALTER TABLE `aflyx_memory` ADD COLUMN `embedding` blob;
ALTER TABLE `aflyx_memory` ADD COLUMN `embedding_model` text DEFAULT '' NOT NULL;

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
