//! Direct Landlock LSM integration using Linux/Android syscalls.
//!
//! No root and no external binary are required. If the running kernel does not
//! implement Landlock, [`abi`] returns `None` and callers must report the degraded
//! mode explicitly or fail closed under the strict profile.

use std::path::Path;
use std::path::PathBuf;

use crate::error::SandboxError;

#[cfg(any(target_os = "linux", target_os = "android"))]
const SYS_LANDLOCK_CREATE_RULESET: libc::c_long = 444;
#[cfg(any(target_os = "linux", target_os = "android"))]
const SYS_LANDLOCK_ADD_RULE: libc::c_long = 445;
#[cfg(any(target_os = "linux", target_os = "android"))]
const SYS_LANDLOCK_RESTRICT_SELF: libc::c_long = 446;
#[cfg(any(target_os = "linux", target_os = "android"))]
const LANDLOCK_CREATE_RULESET_VERSION: u64 = 1;
#[cfg(any(target_os = "linux", target_os = "android"))]
const LANDLOCK_RULE_PATH_BENEATH: u64 = 1;

#[cfg(any(target_os = "linux", target_os = "android"))]
const FS_EXECUTE: u64 = 1 << 0;
#[cfg(any(target_os = "linux", target_os = "android"))]
const FS_WRITE_FILE: u64 = 1 << 1;
#[cfg(any(target_os = "linux", target_os = "android"))]
const FS_READ_FILE: u64 = 1 << 2;
#[cfg(any(target_os = "linux", target_os = "android"))]
const FS_READ_DIR: u64 = 1 << 3;
#[cfg(any(target_os = "linux", target_os = "android"))]
const FS_REMOVE_DIR: u64 = 1 << 4;
#[cfg(any(target_os = "linux", target_os = "android"))]
const FS_REMOVE_FILE: u64 = 1 << 5;
#[cfg(any(target_os = "linux", target_os = "android"))]
const FS_MAKE_CHAR: u64 = 1 << 6;
#[cfg(any(target_os = "linux", target_os = "android"))]
const FS_MAKE_DIR: u64 = 1 << 7;
#[cfg(any(target_os = "linux", target_os = "android"))]
const FS_MAKE_REG: u64 = 1 << 8;
#[cfg(any(target_os = "linux", target_os = "android"))]
const FS_MAKE_SOCK: u64 = 1 << 9;
#[cfg(any(target_os = "linux", target_os = "android"))]
const FS_MAKE_FIFO: u64 = 1 << 10;
#[cfg(any(target_os = "linux", target_os = "android"))]
const FS_MAKE_BLOCK: u64 = 1 << 11;
#[cfg(any(target_os = "linux", target_os = "android"))]
const FS_MAKE_SYM: u64 = 1 << 12;
#[cfg(any(target_os = "linux", target_os = "android"))]
const FS_REFER: u64 = 1 << 13;
#[cfg(any(target_os = "linux", target_os = "android"))]
const FS_TRUNCATE: u64 = 1 << 14;
#[cfg(any(target_os = "linux", target_os = "android"))]
const NET_BIND_TCP: u64 = 1 << 0;
#[cfg(any(target_os = "linux", target_os = "android"))]
const NET_CONNECT_TCP: u64 = 1 << 1;

/// Landlock ABI version supported by the running kernel, if any.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn abi() -> Option<u32> {
    // SAFETY: landlock_create_ruleset(2) with LANDLOCK_CREATE_RULESET_VERSION and a
    // null ruleset pointer is a read-only query defined by the kernel ABI.
    let value = unsafe {
        libc::syscall(
            SYS_LANDLOCK_CREATE_RULESET,
            std::ptr::null::<libc::c_void>(),
            0usize,
            LANDLOCK_CREATE_RULESET_VERSION,
        )
    };
    if value > 0 { Some(value as u32) } else { None }
}

/// Landlock ABI version supported by the running kernel, if any.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
pub fn abi() -> Option<u32> {
    None
}

#[cfg(any(target_os = "linux", target_os = "android"))]
#[repr(C)]
struct RulesetAttr {
    handled_access_fs: u64,
    handled_access_net: u64,
}

#[cfg(any(target_os = "linux", target_os = "android"))]
#[repr(C, packed)]
struct PathBeneathAttr {
    allowed_access: u64,
    parent_fd: i32,
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn handled_access(abi: u32) -> u64 {
    let mut handled = FS_EXECUTE
        | FS_WRITE_FILE
        | FS_READ_FILE
        | FS_READ_DIR
        | FS_REMOVE_DIR
        | FS_REMOVE_FILE
        | FS_MAKE_CHAR
        | FS_MAKE_DIR
        | FS_MAKE_REG
        | FS_MAKE_SOCK
        | FS_MAKE_FIFO
        | FS_MAKE_BLOCK
        | FS_MAKE_SYM;
    if abi >= 2 {
        handled |= FS_REFER;
    }
    if abi >= 3 {
        handled |= FS_TRUNCATE;
    }
    handled
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn open_path(path: &Path) -> Result<i32, SandboxError> {
    let cpath = std::ffi::CString::new(path.to_string_lossy().as_bytes())
        .map_err(|_| SandboxError::Landlock(format!("invalid path: {}", path.display())))?;
    // SAFETY: cpath is a valid NUL-terminated string and flags are constants.
    let fd = unsafe { libc::open(cpath.as_ptr(), libc::O_PATH | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(SandboxError::Landlock(format!(
            "cannot open {} for landlock: {}",
            path.display(),
            std::io::Error::last_os_error()
        )));
    }
    Ok(fd)
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn add_rule(ruleset_fd: i32, path: &Path, access: u64, is_dir: bool) -> Result<(), SandboxError> {
    let parent_fd = open_path(path)?;
    let allowed = if is_dir {
        access
    } else {
        let file_bits = FS_EXECUTE | FS_READ_FILE | FS_WRITE_FILE | FS_TRUNCATE;
        access & file_bits
    };
    let attr = PathBeneathAttr {
        allowed_access: allowed,
        parent_fd,
    };
    // SAFETY: attr is a valid packed path_beneath structure and parent_fd is owned by us.
    let result = unsafe {
        libc::syscall(
            SYS_LANDLOCK_ADD_RULE,
            ruleset_fd as libc::c_long,
            LANDLOCK_RULE_PATH_BENEATH as libc::c_long,
            &attr as *const PathBeneathAttr,
            0usize,
        )
    };
    // SAFETY: parent_fd was opened above and is no longer needed.
    unsafe { libc::close(parent_fd) };
    if result < 0 {
        return Err(SandboxError::Landlock(format!(
            "landlock_add_rule failed for {}: {}",
            path.display(),
            std::io::Error::last_os_error()
        )));
    }
    Ok(())
}

/// Apply a Landlock filesystem policy: read/execute under `read_roots`, read/write under
/// `write_roots`, plus `/dev/null` and `/dev/zero` writable. On ABI >= 4 and when
/// `allow_network` is false, TCP bind/connect are denied (no network rules allowed).
/// Requires the caller to spawn/exec afterwards.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn apply(
    read_roots: &[PathBuf],
    write_roots: &[PathBuf],
    allow_network: bool,
) -> Result<(), SandboxError> {
    let abi = abi().ok_or_else(|| {
        SandboxError::IsolationUnavailable("Landlock is not supported by this kernel".to_string())
    })?;
    let handled = handled_access(abi);
    let handled_net = if abi >= 4 && !allow_network {
        NET_BIND_TCP | NET_CONNECT_TCP
    } else {
        0
    };
    let attr = RulesetAttr {
        handled_access_fs: handled,
        handled_access_net: handled_net,
    };
    let attr_size = if abi >= 4 {
        std::mem::size_of::<RulesetAttr>()
    } else {
        std::mem::size_of::<u64>()
    };
    // SAFETY: attr points to a valid RulesetAttr; flags and size match the syscall ABI.
    let ruleset_fd = unsafe {
        libc::syscall(
            SYS_LANDLOCK_CREATE_RULESET,
            &attr as *const RulesetAttr,
            attr_size,
            0usize,
        )
    };
    if ruleset_fd < 0 {
        return Err(SandboxError::Landlock(format!(
            "landlock_create_ruleset failed: {}",
            std::io::Error::last_os_error()
        )));
    }
    let ruleset_fd = ruleset_fd as i32;
    let result = (|| -> Result<(), SandboxError> {
        let read_access = FS_EXECUTE | FS_READ_FILE | FS_READ_DIR;
        for root in read_roots {
            let is_dir = std::fs::metadata(root).map(|m| m.is_dir()).unwrap_or(false);
            add_rule(ruleset_fd, root, read_access, is_dir)?;
        }
        let write_access = handled;
        for root in write_roots {
            let is_dir = std::fs::metadata(root).map(|m| m.is_dir()).unwrap_or(false);
            add_rule(ruleset_fd, root, write_access, is_dir)?;
        }
        for device in ["/dev/null", "/dev/zero"] {
            let path = PathBuf::from(device);
            if path.exists() {
                add_rule(ruleset_fd, &path, FS_READ_FILE | FS_WRITE_FILE, false)?;
            }
        }
        // SAFETY: prctl(PR_SET_NO_NEW_PRIVS, 1, ...) is required before restrict_self.
        let prctl_result = unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) };
        if prctl_result < 0 {
            return Err(SandboxError::Landlock(format!(
                "PR_SET_NO_NEW_PRIVS failed: {}",
                std::io::Error::last_os_error()
            )));
        }
        // SAFETY: ruleset_fd is a valid Landlock ruleset descriptor.
        let restrict =
            unsafe { libc::syscall(SYS_LANDLOCK_RESTRICT_SELF, ruleset_fd as libc::c_long, 0u32) };
        if restrict < 0 {
            return Err(SandboxError::Landlock(format!(
                "landlock_restrict_self failed: {}",
                std::io::Error::last_os_error()
            )));
        }
        Ok(())
    })();
    // SAFETY: closing the ruleset descriptor after restrict_self is safe.
    unsafe { libc::close(ruleset_fd) };
    result
}

/// Apply Landlock on unsupported platforms (always fails closed).
#[cfg(not(any(target_os = "linux", target_os = "android")))]
pub fn apply(
    _read_roots: &[PathBuf],
    _write_roots: &[PathBuf],
    _allow_network: bool,
) -> Result<(), SandboxError> {
    Err(SandboxError::IsolationUnavailable(
        "Landlock is only available on Linux and Android".to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_probe_does_not_panic() {
        let _ = abi();
    }
}
