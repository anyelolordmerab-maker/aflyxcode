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
