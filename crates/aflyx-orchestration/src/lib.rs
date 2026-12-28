//! Dominio propio de AflyxCode sobre el almacenamiento y backend del vendor.
//!
//! Todo comparte la misma base SQLite (`aflyx_storage::Database`) y las migraciones
//! del vendor; no existe una segunda base ni un segundo servidor.

pub mod authoring;
pub mod context;
pub mod cron;
pub mod error;
pub mod expr;
pub mod graph;
pub mod memory;
pub mod legacy_import;
pub mod runs;
pub mod secrets;
pub mod spec;
pub mod tasks;
pub mod vector;
pub mod workflows;
pub mod workflow_io;
