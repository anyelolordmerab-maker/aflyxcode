//! Export/import de workflows YAML (patrón Cline), validados antes de crear.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct WorkflowBundle {
    pub version: u32,
    pub workflows: Vec<crate::local_automation::WorkflowSpec>,
}

pub fn export(store: &crate::store::Store) -> Result<String> {
    let workflows = store
        .list_local_workflows()?
        .into_iter()
        .filter_map(|value| {
            serde_json::from_value::<crate::local_automation::WorkflowSpec>(
                value.get("spec")?.clone(),
            )
            .ok()
        })
        .collect();
    serde_yaml::to_string(&WorkflowBundle {
        version: 1,
        workflows,
    })
    .context("serializando workflows a YAML")
}

pub fn import(
    store: &crate::store::Store,
    policy: &crate::local_automation::RuntimePolicy,
    yaml: &str,
) -> Result<Vec<String>> {
    let bundle: WorkflowBundle = serde_yaml::from_str(yaml)
        .map_err(|error| anyhow::anyhow!("YAML de workflows inválido: {error}"))?;
    if bundle.version != 1 {
        bail!("versión de bundle no soportada: {}", bundle.version);
    }
    let mut ids = Vec::new();
    for workflow in bundle.workflows {
        workflow
            .validate(policy)
            .map_err(|error| anyhow::anyhow!("workflow '{}' inválido: {error}", workflow.name))?;
        ids.push(store.create_local_workflow(&workflow)?);
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> crate::local_automation::RuntimePolicy {
        crate::local_automation::RuntimePolicy {
            workspace_root: std::env::temp_dir(),
            allowed_executables: vec!["echo".into()],
            allowed_termux_commands: Vec::new(),
            max_runtime_seconds: 300,
            max_actions: 32,
        }
    }

    #[test]
    fn roundtrip_yaml_con_cron() {
        let spec = crate::local_automation::WorkflowSpec {
            name: "diario".into(),
            trigger: crate::local_automation::Trigger::Cron {
                expression: "0 9 * * 1-5".into(),
                timezone: "America/New_York".into(),
            },
            actions: vec![crate::local_automation::Action::Delay { milliseconds: 10 }],
            max_runtime_seconds: 60,
            enabled: true,
        };
        let bundle = WorkflowBundle {
            version: 1,
            workflows: vec![spec],
        };
        let yaml = serde_yaml::to_string(&bundle).expect("yaml");
        let parsed: WorkflowBundle = serde_yaml::from_str(&yaml).expect("parse");
        assert_eq!(parsed.version, 1);
        match &parsed.workflows[0].trigger {
            crate::local_automation::Trigger::Cron { timezone, .. } => {
                assert_eq!(timezone, "America/New_York")
            }
            _ => panic!("debe conservar cron"),
        }
        parsed.workflows[0].validate(&policy()).expect("válido");
    }

    #[test]
    fn rechaza_version_desconocida() {
        let yaml = "version: 9\nworkflows: []\n";
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let unique = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("aflyx-yaml-{}-{unique}.sqlite", std::process::id()));
        let store = crate::store::Store::open(&path).expect("store");
        assert!(import(&store, &policy(), yaml).is_err());
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn error_real_del_yaml_http() {
        let yaml = r#"version: 1
workflows:
  - name: http-cron
    trigger:
      type: cron
      expression: "0 9 * * 1-5"
      timezone: America/New_York
    actions:
      - kind: delay
        milliseconds: 10
    max_runtime_seconds: 60
    enabled: true
"#;
        match serde_yaml::from_str::<WorkflowBundle>(yaml) {
            Ok(bundle) => assert_eq!(bundle.workflows.len(), 1),
            Err(error) => panic!("SERDE_YAML_ERROR: {error}"),
        }
    }
}
