#![allow(dead_code)] // Módulo compartido por CLI, TUI y daemon; cada bin usa un subconjunto.
//! Herramientas de andamiaje, portabilidad e ingeniería inversa del CLI `aflyx`.
//!
//! Los comandos se registran en `aflyx_main.rs`; este módulo sólo agrupa su
//! implementación para que puedan probarse de forma aislada.

pub mod api;
pub mod codemode;
pub mod diffview;
pub mod port;
pub mod reverse;
pub mod scaffold;
pub mod templates;
