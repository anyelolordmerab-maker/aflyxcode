//! Sandbox de sistema operativo con degradación explícita por plataforma.
//!
//! - Linux: `bwrap` (bubblewrap) si existe; si no, política de la app.
//! - macOS: `sandbox-exec` si existe.
//! - Termux/Android: no hay namespaces sin root; se aplica política de la app
//!   (confinamiento de rutas y allowlist de dominios en las tools que hacen red).
//! - Windows: sin Job Object desde std; política de la app.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SandboxPlan {
    pub backend: &'static str,
    pub program: String,
    pub args: Vec<String>,
    pub network_isolated: bool,
    pub note: String,
}

pub fn is_termux() -> bool {
    std::env::var("PREFIX")
        .map(|prefix| prefix.contains("com.termux"))
        .unwrap_or(false)
        || std::env::var("TERMUX_VERSION").is_ok()
}

fn command_exists(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// Plan de ejecución para un comando de shell dentro de `root`.
pub fn shell_plan(root: &Path, command: &str, deny_network: bool) -> SandboxPlan {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    if cfg!(windows) {
        return SandboxPlan {
            backend: "app-policy",
            program: "cmd".into(),
            args: vec!["/C".into(), command.into()],
            network_isolated: false,
            note: "Windows: sin Job Object desde std; se aplica política de la app".into(),
        };
    }
    if !is_termux() && cfg!(target_os = "linux") {
        if let Some(bwrap) = command_exists("bwrap") {
            let mut args = vec![
                "--die-with-parent".to_string(),
                "--ro-bind".into(),
                "/".into(),
                "/".into(),
                "--dev".into(),
                "/dev".into(),
                "--proc".into(),
                "/proc".into(),
                "--bind".into(),
                root.display().to_string(),
                root.display().to_string(),
                "--chdir".into(),
                root.display().to_string(),
            ];
            if deny_network {
                args.push("--unshare-net".into());
            }
            args.extend(["sh".into(), "-c".into(), command.into()]);
            return SandboxPlan {
                backend: "bwrap",
                program: bwrap.display().to_string(),
                args,
                network_isolated: deny_network,
                note: "Linux: bubblewrap con filesystem confinado al workspace".into(),
            };
        }
    }
    if cfg!(target_os = "macos") && deny_network {
        if let Some(exec) = command_exists("sandbox-exec") {
            return SandboxPlan {
                backend: "sandbox-exec",
                program: exec.display().to_string(),
                args: vec![
                    "-p".into(),
                    "(version 1)(allow default)(deny network*)".into(),
                    "sh".into(),
                    "-c".into(),
                    command.into(),
                ],
                network_isolated: true,
                note: "macOS: sandbox-exec con red denegada".into(),
            };
        }
    }
    SandboxPlan {
        backend: "app-policy",
        program: "sh".into(),
        args: vec!["-c".into(), command.into()],
        network_isolated: false,
        note: if is_termux() {
            "Termux/Android: sin namespaces sin root; confinamiento de rutas y dominios en la app"
                .into()
        } else {
            "Sin backend de sandbox disponible; política de la app".into()
        },
    }
}

/// Comprueba si un host está permitido por la allowlist (sufijo exacto de dominio).
pub fn host_allowed(host: &str, allowed: &[String]) -> bool {
    if allowed.is_empty() {
        return true;
    }
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    allowed.iter().any(|domain| {
        let domain = domain.trim_start_matches('.').to_ascii_lowercase();
        host == domain || host.ends_with(&format!(".{domain}"))
    })
}

pub fn host_of(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split('/').next()?;
    let host = authority.rsplit('@').next()?.split(':').next()?;
    (!host.is_empty()).then(|| host.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_actual_es_ejecutable_y_declara_su_backend() {
        let plan = shell_plan(Path::new("."), "printf hola", true);
        assert!(!plan.program.is_empty());
        assert!(plan.args.iter().any(|arg| arg.contains("printf hola")));
        assert!(["bwrap", "sandbox-exec", "app-policy"].contains(&plan.backend));
        if plan.backend == "app-policy" {
            assert!(!plan.network_isolated);
            assert!(!plan.note.is_empty());
        }
    }

    #[test]
    fn dominios_se_comparan_por_sufijo_exacto() {
        let allowed = vec!["example.com".to_string(), "api.github.com".to_string()];
        assert!(host_allowed("example.com", &allowed));
        assert!(host_allowed("sub.example.com", &allowed));
        assert!(host_allowed("api.github.com", &allowed));
        assert!(!host_allowed("notexample.com", &allowed));
        assert!(!host_allowed("github.com", &allowed));
        assert!(host_allowed("cualquiera.test", &[]));
    }

    #[test]
    fn allowlist_nunca_acepta_sufijo_parcial() {
        let mut seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos() as u64;
        let mut rng = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            (seed >> 33) as u32
        };
        for _ in 0..200 {
            let a = format!("h{}", rng() % 1000);
            let b = format!("d{}", rng() % 1000);
            let domain = format!("{a}.{b}.test");
            let allowed = vec![format!("{b}.test")];
            assert!(host_allowed(&domain, &allowed));
            assert!(!host_allowed(&format!("{a}{b}.test"), &allowed));
            assert!(!host_allowed(&format!("{b}.test.evil"), &allowed));
        }
    }

    #[test]
    fn host_de_url() {
        assert_eq!(
            host_of("https://api.github.com/repos").as_deref(),
            Some("api.github.com")
        );
        assert_eq!(
            host_of("http://usuario:pass@localhost:8080/x").as_deref(),
            Some("localhost")
        );
        assert_eq!(host_of("sin-esquema"), None);
    }
}
