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
