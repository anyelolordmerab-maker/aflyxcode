//! Capacidades propias de AflyxCode portadas al almacenamiento y backend del vendor.
//!
//! Todo comparte la misma base SQLite (`aflyx_storage::Database`) y las migraciones
//! del vendor; no existe una segunda base ni un segundo servidor.

pub mod cron;
pub mod memory;
pub mod tasks;
pub mod workflow_engine;
pub mod workflows;

use aflyx_storage::Database;
use std::sync::Arc;

/// Handle compartido del dominio propio; el servidor vendor lo inyecta en su estado.
#[derive(Clone)]
pub struct Features {
    db: Arc<Database>,
}

impl Features {
    pub fn new(db: Database) -> Self {
        Self { db: Arc::new(db) }
    }

    /// Base en memoria con el schema y las migraciones del vendor (tests y herramientas).
    pub fn memory() -> anyhow::Result<Self> {
        Ok(Self::new(Database::memory()?))
    }

    pub fn db(&self) -> &Database {
        &self.db
    }
}
