//! AflyxCode sandbox: rootless fail-closed confinement for workflows, tools and Termux.
//!
//! Layered isolation:
//! - component-by-component workspace confinement (symlink/escape rejection);
//! - per-run scratch directory with 0700 permissions and automatic cleanup;
//! - minimal environment and protected policy files;
//! - real isolation backends when available: bubblewrap namespaces, Landlock LSM via
//!   direct syscalls, seccomp capability reporting; explicit degraded mode otherwise.

pub mod confinement;
pub mod error;
pub mod landlock;
pub mod policy;
pub mod process;

pub use confinement::{
    canonical_workspace, is_protected_policy_path, resolve_from_canonical, resolve_inside_root,
    resolve_workspace_path,
};
pub use error::SandboxError;
pub use policy::{SandboxConfig, SandboxProfile};
pub use process::{
    Capabilities, ExecRequest, Sandbox, ScratchDir, WrappedShell, detect_capabilities,
    run_confined, shell_quote,
};
