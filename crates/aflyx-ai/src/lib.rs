//! `aflyx-ai`: provider-neutral LLM client for the AflyxCode Rust port (port of `packages/ai` plus the
//! provider/catalog/credential parts of `packages/core`). See `README.md`.

pub mod aisdk;
pub mod client;
pub mod compile;
pub mod decision;
pub mod error;
pub mod image;
pub mod js_date;
pub mod json;
pub mod media;
pub mod protocols;
pub mod response;
pub mod route;
pub mod types;
pub mod video;

pub use client::{Client, Compiled, LLMStream, StreamDriver, StreamOptions};
pub use error::{AIError, ErrorKind, HttpContext, ProviderConfigurationError, ProviderError};
pub use media::{MediaAsset, MediaSource};
pub use response::{LLMResponse, ResponseState};
pub use route::{Endpoint, LanguageModel, Route};
pub use tokio_util::sync::CancellationToken;
pub use types::*;
pub mod catalog;
pub mod credentials;
pub mod modalities;
pub mod providers;
pub mod retry;
#[doc(hidden)]
pub mod testing;
