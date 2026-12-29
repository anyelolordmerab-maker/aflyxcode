//! YAML bundle compatibility for the canonical vendor workflow domain.
//!
//! Version 1 accepts the legacy linear workflow shape. Version 2 exports the full
//! vendor WorkflowSpec, including DAGs, variables and secret references. Import never
//! enables or approves a workflow; every new workflow requires the normal approval path.

use serde::{Deserialize, Serialize};
use serde_yaml::Value as YamlValue;

use aflyx_storage::Database;

use crate::spec::WorkflowSpec;
use crate::workflows::{create_workflows_unapproved, list_workflows, spec_hash};

const MAX_BUNDLE_BYTES: usize = 4 * 1024 * 1024;
const MAX_WORKFLOWS: usize = 200;

#[derive(Debug, Serialize)]
struct WorkflowBundleV2 {
    version: u32,
    workflows: Vec<WorkflowSpec>,
}

#[derive(Debug, Deserialize)]
struct RawWorkflowBundle {
    version: u32,
    workflows: Vec<YamlValue>,
}

/// Exports the current vendor workflows as a version 2 YAML bundle.
pub fn export_yaml(db: &Database) -> anyhow::Result<String> {
    let rows = list_workflows(db)?;
    anyhow::ensure!(
        rows.len() <= MAX_WORKFLOWS,
        "too many workflows to export (maximum {MAX_WORKFLOWS})"
    );
    let mut workflows = Vec::with_capacity(rows.len());
    for row in rows {
        let mut spec = WorkflowSpec::parse(&row.spec)
            .map_err(|error| anyhow::anyhow!("stored workflow {} is invalid: {error}", row.id))?;
        spec.enabled = row.enabled;
        workflows.push(spec);
    }
    let yaml = serde_yaml::to_string(&WorkflowBundleV2 {
        version: 2,
        workflows,
    })?;
    anyhow::ensure!(
        yaml.len() <= MAX_BUNDLE_BYTES,
        "workflow bundle exceeds {MAX_BUNDLE_BYTES} bytes"
    );
    Ok(yaml)
}

/// Imports version 1 legacy linear bundles or version 2 vendor bundles.
/// Existing identical specs in the same directory are reused; new entries are
/// always disabled and unapproved, regardless of the bundle's historical enabled flag.
pub fn import_yaml(db: &Database, yaml: &str, directory: &str) -> anyhow::Result<Vec<String>> {
    anyhow::ensure!(
        yaml.len() <= MAX_BUNDLE_BYTES,
        "workflow bundle exceeds {MAX_BUNDLE_BYTES} bytes"
    );
    let bundle: RawWorkflowBundle = serde_yaml::from_str(yaml)
        .map_err(|error| anyhow::anyhow!("invalid YAML bundle: {error}"))?;
    anyhow::ensure!(
        matches!(bundle.version, 1 | 2),
        "unsupported workflow bundle version: {}",
        bundle.version
    );
    anyhow::ensure!(
        bundle.workflows.len() <= MAX_WORKFLOWS,
        "too many workflows in bundle (maximum {MAX_WORKFLOWS})"
    );
    let directory = std::fs::canonicalize(directory)
        .map_err(|error| anyhow::anyhow!("workflow import directory is invalid: {error}"))?;
    anyhow::ensure!(
        directory.is_dir(),
        "workflow import directory is not a directory"
    );
    let directory = directory.to_string_lossy().into_owned();

    let mut prepared = Vec::with_capacity(bundle.workflows.len());
    for (index, raw) in bundle.workflows.into_iter().enumerate() {
        let mut spec: WorkflowSpec = serde_yaml::from_value(raw)
            .map_err(|error| anyhow::anyhow!("workflows[{index}] is invalid: {error}"))?;
        spec.enabled = false;
        spec.validate()
            .map_err(|error| anyhow::anyhow!("workflows[{index}] failed validation: {error}"))?;
        let serialized = serde_json::to_string(&spec)?;
        let hash = spec_hash(&serialized);
        prepared.push((serialized, hash));
    }

    let existing = list_workflows(db)?;
    let mut known = std::collections::HashMap::new();
    for workflow in existing {
        let hash = match WorkflowSpec::parse(&workflow.spec) {
            Ok(mut spec) => {
                spec.enabled = false;
                spec_hash(&serde_json::to_string(&spec)?)
            }
            Err(_) => spec_hash(&workflow.spec),
        };
        known.insert((workflow.directory, hash), workflow.id);
    }
    let mut pending = std::collections::HashSet::new();
    let mut new_specs = Vec::new();
    let mut new_hashes = Vec::new();
    for (serialized, hash) in &prepared {
        let key = (directory.clone(), hash.clone());
        if known.contains_key(&key) || !pending.insert(hash.clone()) {
            continue;
        }
        new_specs.push((serialized.clone(), directory.clone()));
        new_hashes.push(hash.clone());
    }

    let created = create_workflows_unapproved(db, &new_specs)?;
    for (hash, workflow) in new_hashes.into_iter().zip(created) {
        known.insert((directory.clone(), hash), workflow.id);
    }

    prepared
        .into_iter()
        .map(|(_, hash)| {
            known
                .get(&(directory.clone(), hash))
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("imported workflow identity was not recorded"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::get_workflow;

    fn database() -> Database {
        Database::memory().unwrap()
    }

    fn legacy_bundle() -> &'static str {
        r#"version: 1
workflows:
  - name: legacy-greeting
    trigger:
      type: manual
    actions:
      - kind: delay
        milliseconds: 10
    max_runtime_seconds: 30
    enabled: true
"#
    }

    #[test]
    fn imports_legacy_yaml_into_vendor_domain_without_enabling_or_approving() {
        let db = database();
        let workspace = tempfile::tempdir().unwrap();
        let directory = workspace.path().to_str().unwrap();
        let ids = import_yaml(&db, legacy_bundle(), directory).unwrap();
        assert_eq!(ids.len(), 1);
        let workflow = get_workflow(&db, &ids[0]).unwrap().unwrap();
        assert!(!workflow.enabled);
        assert!(!workflow.approved);
        let spec = WorkflowSpec::parse(&workflow.spec).unwrap();
        assert!(!spec.enabled);
        assert_eq!(spec.name, "legacy-greeting");

        let repeated = import_yaml(&db, legacy_bundle(), directory).unwrap();
        assert_eq!(repeated, ids);
        assert_eq!(list_workflows(&db).unwrap().len(), 1);
    }

    #[test]
    fn vendor_yaml_roundtrip_preserves_variables_and_full_spec() {
        let db = database();
        let workspace = tempfile::tempdir().unwrap();
        let directory = workspace.path().to_str().unwrap();
        let source = r#"version: 2
workflows:
  - name: vendor-greeting
    trigger:
      type: manual
    actions:
      - kind: delay
        milliseconds: 10
    max_runtime_seconds: 30
    enabled: true
    vars:
      greeting: hello
    secrets: []
"#;
        let ids = import_yaml(&db, source, directory).unwrap();
        let exported = export_yaml(&db).unwrap();
        assert!(exported.contains("version: 2"));
        assert!(exported.contains("vendor-greeting"));
        let spec = WorkflowSpec::parse(&get_workflow(&db, &ids[0]).unwrap().unwrap().spec).unwrap();
        assert_eq!(
            spec.vars
                .get("greeting")
                .and_then(serde_json::Value::as_str),
            Some("hello")
        );
        let imported_again = database();
        assert_eq!(
            import_yaml(&imported_again, &exported, directory)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn validates_every_workflow_before_inserting_the_bundle() {
        let db = database();
        let workspace = tempfile::tempdir().unwrap();
        let bundle = r#"version: 1
workflows:
  - name: valid-first
    trigger:
      type: manual
    actions:
      - kind: delay
        milliseconds: 10
    max_runtime_seconds: 30
  - name: invalid-second
    trigger:
      type: unsupported
    actions: []
    max_runtime_seconds: 30
"#;
        assert!(import_yaml(&db, bundle, workspace.path().to_str().unwrap()).is_err());
        assert!(list_workflows(&db).unwrap().is_empty());
    }

    #[test]
    fn rejects_unknown_bundle_versions_and_oversized_inputs() {
        let db = database();
        assert!(
            import_yaml(
                &db,
                "version: 9\nworkflows: []\n",
                std::env::temp_dir().to_str().unwrap()
            )
            .is_err()
        );
        assert!(
            import_yaml(
                &db,
                &format!("{}{}", " ".repeat(MAX_BUNDLE_BYTES), " "),
                std::env::temp_dir().to_str().unwrap()
            )
            .is_err()
        );
    }
}
