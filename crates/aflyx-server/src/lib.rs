//! aflyx v2 HTTP API server — wire-compatible with `assets/openapi.json`.
//!
//! The engine is abstracted behind the generated [`Backend`] trait (one method per OpenAPI
//! operation). This crate owns transport concerns: routing, request decoding and 400 shapes,
//! envelopes, the error table, auth (Basic / `auth_token` / pairing cookie), CORS, readiness,
//! SSE framing, raw file reads, PTY WebSockets and web-UI serving. See `README.md`.

pub mod app;
pub mod auth;
pub mod backend;
mod browser_tunnel;
pub mod context;
mod context_plan;
pub mod cors;
pub mod error;
pub mod fsread;
pub mod generated;
mod handlers;
pub mod ids;
pub mod location;
mod lsp;
mod machine_link;
mod mcp_client;
mod orchestration;
pub mod pty;
pub mod request_site;
pub(crate) mod router;
mod security;
pub mod server;
pub mod service;
pub mod sse;
pub mod support;
pub mod validate;
pub mod webui;
pub mod workflow_dispatch;

pub use app::Status;
pub use backend::*;
pub use context::{LocationRef, RequestContext, ServerMeta};
pub use error::ApiError;
pub use generated::{Backend, Envelope, OPS, Op, OpMeta, Scope};
pub use server::{RouterHandle, RunningServer, ServerOptions, router, serve};

/// Dominio nativo obligatorio de Aflyx: todo backend expone la base compartida del vendor
/// y el ejecutor de workflows del Engine. El método de ejecución tiene implementación por
/// defecto para dobles de prueba que no levantan runner, pero nunca se usa para simular
/// una feature: el binario real implementa la ejecución con el registro de herramientas.
#[async_trait::async_trait]
pub trait NativeBackend: Send + Sync + 'static {
    fn database(&self) -> aflyx_storage::Database;

    async fn execute_workflow(
        &self,
        _workflow_id: String,
        _run_id: String,
        _session_id: Option<String>,
        _directory: String,
    ) -> Result<aflyx_orchestration::spec::WorkflowResult, String> {
        Err("workflow execution is not available in this backend".to_string())
    }

    /// Reanuda un run previamente suspendido en una aprobación humana.
    async fn resume_workflow(
        &self,
        _checkpoint_json: String,
    ) -> Result<aflyx_orchestration::spec::WorkflowResult, String> {
        Err("workflow resume is not available in this backend".to_string())
    }

    /// Cancela un run de workflow activo (señal cooperativa; el motor la observa entre nodos).
    fn cancel_workflow_run(&self, _run_id: &str) -> bool {
        false
    }

    /// Publica un evento de orquestación en el bus (SSE `/api/event`).
    fn publish_event(&self, _kind: &str, _data: serde_json::Value) {}

    /// Búsqueda híbrida de memoria (proveedor de embeddings + fallback explícito).
    async fn search_memory_hybrid(
        &self,
        _query: String,
        _scope: Option<String>,
        _scope_id: Option<String>,
        _limit: u32,
        _semantic_weight: f32,
        _lexical_weight: f32,
    ) -> Result<serde_json::Value, String> {
        Err("hybrid memory search is not available in this backend".to_string())
    }
}

/// The OpenAPI document served at `/openapi.json`.
pub const OPENAPI_JSON: &str = include_str!("../../../assets/openapi.json");
