//! Durable non-session domain events in the vendor event store.
//!
//! SessionEvent remains owned by aflyx-core::Bus and its session projections. This aggregate is
//! reserved for global AflyxCode domain events and legacy journal compatibility; it shares the
//! vendor event/event_sequence tables and one monotonic cursor.

use aflyx_storage::Database;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const AGGREGATE_ID: &str = "aflyx:global-events";
const MAX_KIND: usize = 200;
const MAX_PAYLOAD: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainEvent {
    pub cursor: i64,
    /// Legacy-compatible Unix seconds.
    pub timestamp: i64,
    pub kind: String,
    /// Raw payload string, preserving the old /v1/events wire contract.
    pub payload: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventPage {
    pub events: Vec<DomainEvent>,
    /// Advances over scanned rows even when a kind filter excludes them.
    pub next_cursor: i64,
}

fn sensitive_key(key: &str) -> bool {
    let normalized = key
        .chars()
        .filter(|character| *character != '_' && *character != '-')
        .flat_map(char::to_lowercase)
        .collect::<String>();
    matches!(
        normalized.as_str(),
        "password" | "passwordhash" | "token" | "apitoken" | "authtoken"
            | "accesstoken" | "refreshtoken" | "sessiontoken" | "bearertoken"
            | "secret" | "clientsecret" | "apikey" | "authorization"
            | "credential" | "credentials" | "privatekey" | "signingkey"
            | "accesskey" | "refreshkey" | "cookie"
    ) || normalized.ends_with("token")
        || normalized.ends_with("secret")
        || normalized.ends_with("password")
        || normalized.ends_with("apikey")
        || normalized.ends_with("privatekey")
        || normalized.ends_with("credential")
}

fn redact_sensitive(value: &Value) -> Value {
    match value {
        Value::Object(object) => {
            let mut redacted = serde_json::Map::new();
            for (key, value) in object {
                redacted.insert(
                    key.clone(),
                    if sensitive_key(key) {
                        Value::String("[redacted]".to_string())
                    } else {
                        redact_sensitive(value)
                    },
                );
            }
            Value::Object(redacted)
        }
        Value::Array(values) => {
            Value::Array(values.iter().map(redact_sensitive).collect())
        }
        _ => value.clone(),
    }
}

/// Append a global domain event to the vendor event store. The operation and sequence allocation
/// are atomic; callers may treat a post-commit journal error as best-effort when the domain state
/// has already committed.
pub fn append(db: &Database, kind: &str, payload: &Value) -> Result<i64> {
    anyhow::ensure!(
        !kind.trim().is_empty()
            && kind.len() <= MAX_KIND
            && !kind.chars().any(char::is_control),
        "domain event kind is invalid"
    );
    let safe_payload = redact_sensitive(payload);
    let payload_json = serde_json::to_string(&safe_payload)?;
    anyhow::ensure!(
        payload_json.len() <= MAX_PAYLOAD && !payload_json.contains('\0'),
        "domain event payload exceeds the event safety limit"
    );
    let timestamp_ms = aflyx_schema::id::now_ms() as i64;
    let data = serde_json::json!({
        "timestampMs": timestamp_ms,
        "payload": safe_payload
    })
    .to_string();
    let id = aflyx_schema::id::event();

    db.immediate(|connection| {
        let current: i64 = connection
            .query_row(
                "SELECT seq FROM event_sequence WHERE aggregate_id = ?1",
                params![AGGREGATE_ID],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(0);
        let next = current.saturating_add(1);
        connection.execute(
            "INSERT INTO event_sequence (aggregate_id,seq,owner_id)
             VALUES (?1,?2,NULL)
             ON CONFLICT(aggregate_id) DO UPDATE SET seq=excluded.seq",
            params![AGGREGATE_ID, next],
        )?;
        connection.execute(
            "INSERT INTO event (id,aggregate_id,seq,type,data)
             VALUES (?1,?2,?3,?4,?5)",
            params![id, AGGREGATE_ID, next, kind, data],
        )?;
        Ok(next)
    })
}

/// Read a bounded page after a global cursor. Filtering happens after scanning so next_cursor
/// always advances and a stream cannot get stuck behind a page containing only other event kinds.
pub fn list_since(
    db: &Database,
    after: i64,
    limit: u32,
    kind: Option<&str>,
) -> Result<EventPage> {
    let rows: Vec<(i64, String, String)> = db.with(|connection| {
        let mut statement = connection.prepare(
            "SELECT seq,type,data FROM event
             WHERE aggregate_id=?1 AND seq>?2
             ORDER BY seq ASC LIMIT ?3",
        )?;
        let rows = statement.query_map(
            params![AGGREGATE_ID, after.max(0), limit.clamp(1, 500)],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })?;

    let next_cursor = rows.last().map(|row| row.0).unwrap_or(after.max(0));
    let mut events = Vec::with_capacity(rows.len());
    for (cursor, kind_name, raw) in rows {
        let data: Value = serde_json::from_str(&raw)?;
        let timestamp = data
            .get("legacyTimestampSeconds")
            .and_then(Value::as_i64)
            .or_else(|| {
                data.get("timestampMs")
                    .and_then(Value::as_i64)
                    .map(|value| value / 1000)
            })
            .unwrap_or(0);
        let payload = data
            .get("legacyPayload")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| data.get("payload").map(serde_json::Value::to_string))
            .unwrap_or_default();
        if kind.is_none_or(|filter| filter == "all" || filter == kind_name) {
            events.push(DomainEvent {
                cursor,
                timestamp,
                kind: kind_name,
                payload,
            });
        }
    }
    Ok(EventPage { events, next_cursor })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_events_redact_secret_material_recursively() {
        let db = Database::memory().unwrap();
        append(
            &db,
            "credential.updated",
            &serde_json::json!({
                "token": "secret-value",
                "nested": { "api_key": "private-value", "name": "safe" }
            }),
        )
        .unwrap();
        let page = list_since(&db, 0, 10, None).unwrap();
        let payload: Value = serde_json::from_str(&page.events[0].payload).unwrap();
        assert_eq!(payload["token"], "[redacted]");
        assert_eq!(payload["nested"]["api_key"], "[redacted]");
        assert_eq!(payload["nested"]["name"], "safe");
    }

    #[test]
    fn global_event_cursor_advances_across_filtered_pages() {
        let db = Database::memory().unwrap();
        append(&db, "memory.created", &serde_json::json!({"id":"m1"})).unwrap();
        append(&db, "task.created", &serde_json::json!({"id":"t1"})).unwrap();

        let first = list_since(&db, 0, 1, Some("memory.created")).unwrap();
        assert_eq!(first.events.len(), 1);
        assert_eq!(first.next_cursor, 1);

        let filtered = list_since(&db, first.next_cursor, 10, Some("memory.created")).unwrap();
        assert!(filtered.events.is_empty());
        assert_eq!(filtered.next_cursor, 2);

        let all = list_since(&db, 0, 10, None).unwrap();
        assert_eq!(all.events.len(), 2);
        assert_eq!(all.events[1].kind, "task.created");
        assert_eq!(all.events[1].payload, r#"{"id":"t1"}"#);
    }
}
