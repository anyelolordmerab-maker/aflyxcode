#![allow(dead_code)]
//! Shared helpers: run the built binary with isolated XDG directories.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub mod releases;

pub struct Env {
    pub root: tempfile::TempDir,
    /// `root` canonicalized. The Windows temporary directory can have short (8.3) names (`RUNNER~1`), and Git and
    /// the snapshot store name a repository by its long, real path, so the commands run in that.
    base: PathBuf,
}

/// Resolve the built `aflyx` binary across package/workspace test targets.
pub fn binary() -> PathBuf {
    if let Ok(explicit) = std::env::var("AFLYX_TEST_BIN") {
        return PathBuf::from(explicit);
    }
    if let Some(path) = option_env!("CARGO_BIN_EXE_aflyx") {
        return PathBuf::from(path);
    }
    if let Some(path) = option_env!("CARGO_BIN_EXE_aflyx_cli") {
        return PathBuf::from(path);
    }
    let exe = if cfg!(windows) { "aflyx.exe" } else { "aflyx" };
    if let Ok(target_dir) = std::env::var("CARGO_TARGET_DIR") {
        return PathBuf::from(target_dir).join("debug").join(exe);
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .and_then(Path::parent)
        .map(|root| root.join("target").join("debug").join(exe))
        .unwrap_or_else(|| PathBuf::from(exe))
}

impl Env {
    pub fn new() -> Env {
        let root = tempfile::tempdir().unwrap();
        for d in ["home", "data", "config", "state", "cache", "work"] {
            std::fs::create_dir_all(root.path().join(d)).unwrap();
        }
        let base = aflyx_util::fs::canonicalize(root.path()).unwrap();
        Env { root, base }
    }

    pub fn path(&self, p: &str) -> PathBuf {
        self.base.join(p)
    }

    pub fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(binary());
        c.args(args)
            .current_dir(self.path("work"))
            .env("HOME", self.path("home"))
            .env("USERPROFILE", self.path("home"))
            .env("XDG_DATA_HOME", self.path("data"))
            .env("XDG_CONFIG_HOME", self.path("config"))
            .env("XDG_STATE_HOME", self.path("state"))
            .env("XDG_CACHE_HOME", self.path("cache"))
            .env("PWD", self.path("work"))
            .env("AFLYX_DISABLE_MODELS_FETCH", "1")
            .env("AFLYX_DISABLE_AUTOUPDATE", "1")
            // Test-only: the local model discovery plugins ask a dead port, never a real LM Studio, Ollama or vLLM.
            .env("AFLYX_TEST_LOCAL_PROVIDER_ORIGIN", "http://127.0.0.1:9")
            .env_remove("AFLYX_TEST_HOME")
            .env_remove("AFLYX_CONFIG_DIR")
            .env_remove("AFLYX_PASSWORD")
            .env_remove("AFLYX_SERVER_PASSWORD")
            .env_remove("NO_COLOR")
            .env_remove("AFLYX_PRINT_LOGS")
            .stdin(std::process::Stdio::null());
        c
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }
}

/// Output text with `\n` line ends: the CLI ends its lines with `os.EOL`, which is `\r\n` on Windows.
pub fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).replace("\r\n", "\n")
}

pub fn exists(p: &Path) -> bool {
    p.exists()
}

/// What `aflyx --version` prints: the aflyx build (`AFLYX_BUILD_VERSION`, always set by build.rs unless set empty) and
/// the aflyx version.
pub fn version_line() -> String {
    match option_env!("AFLYX_BUILD_VERSION") {
        Some(build) if !build.is_empty() => {
            format!("aflyx v{build} (aflyx {})\n", env!("CARGO_PKG_VERSION"))
        }
        _ => format!("aflyx v{}\n", env!("CARGO_PKG_VERSION")),
    }
}
