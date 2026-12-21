//! Error type for sandbox and confinement operations.

use std::path::PathBuf;

/// Errors returned by workspace confinement, policy loading and process isolation.
#[derive(Debug, thiserror::Error)]
pub enum SandboxError {
    #[error("workspace error: {0}")]
    Workspace(String),
    #[error("path escapes workspace: {0}")]
    PathEscape(String),
    #[error("path contains a broken symlink: {0}")]
    BrokenSymlink(String),
    #[error("protected path cannot be modified by workflows: {0}")]
    ProtectedPath(PathBuf),
    #[error("invalid sandbox policy: {0}")]
    InvalidPolicy(String),
    #[error("sandbox policy integrity check failed: {0}")]
    PolicyIntegrity(String),
    #[error("command is not allowed by sandbox policy: {0}")]
    CommandDenied(String),
    #[error("required isolation is unavailable: {0}")]
    IsolationUnavailable(String),
    #[error("landlock error: {0}")]
    Landlock(String),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
}
