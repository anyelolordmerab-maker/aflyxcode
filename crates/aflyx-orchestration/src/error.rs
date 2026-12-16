//! Errores de dominio clasificables para traducirlos a respuestas HTTP coherentes.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Invalid,
    NotFound,
    Conflict,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainError {
    pub kind: Kind,
    pub message: String,
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for DomainError {}

pub fn invalid(message: impl Into<String>) -> anyhow::Error {
    DomainError {
        kind: Kind::Invalid,
        message: message.into(),
    }
    .into()
}

pub fn not_found(message: impl Into<String>) -> anyhow::Error {
    DomainError {
        kind: Kind::NotFound,
        message: message.into(),
    }
    .into()
}

pub fn conflict(message: impl Into<String>) -> anyhow::Error {
    DomainError {
        kind: Kind::Conflict,
        message: message.into(),
    }
    .into()
}

/// Extrae el error de dominio si la cadena de contexto lo conserva.
pub fn domain(error: &anyhow::Error) -> Option<&DomainError> {
    error
        .chain()
        .find_map(|cause| cause.downcast_ref::<DomainError>())
}
