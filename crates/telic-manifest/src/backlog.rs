//! Declarative multi-task backlog model, strict YAML/JSON loader, and deterministic
//! topological DAG validator for `telic backlog` and `telic apply --backlog`.
//!
//! Task progress is NEVER stored in an external JSON file: each task maps to one
//! deterministic durable Run identity `run:backlog:<backlog_id>:<task.id>` queried
//! directly from the `SQLite` `StateRoot` store.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{ManifestError, ManifestResult};
use crate::yaml::parse_document_file;

/// Declarative multi-task backlog specification (`backlog.yaml` or `backlog.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BacklogSpec {
    /// Stable backlog identifier used to derive deterministic per-task Run IDs.
    pub backlog_id: String,
    /// Optional default manifest path relative to the backlog file or workspace root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest: Option<String>,
    /// Optional default workspace workflow name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<String>,
    /// Ordered list of tasks forming an acyclic dependency graph.
    pub tasks: Vec<BacklogTask>,
}

/// One durable convergence task inside a [`BacklogSpec`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BacklogTask {
    /// Unique task identifier within the owning backlog.
    pub id: String,
    /// Optional human-readable description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Input JSON payload passed to the manifest flow for this task.
    #[serde(default = "default_empty_object")]
    pub input: Value,
    /// Upstream task IDs that must complete before this task may start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    /// Optional per-task manifest path override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest: Option<String>,
    /// Optional per-task workspace workflow override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<String>,
}

fn default_empty_object() -> Value {
    json!({})
}

/// Derive the deterministic durable Run identity for a backlog task.
#[must_use]
pub fn backlog_task_run_id(backlog_id: &str, task_id: &str) -> String {
    format!("run:backlog:{backlog_id}:{task_id}")
}

/// Load, strictly parse, and validate a YAML or JSON [`BacklogSpec`] file.
///
/// # Errors
///
/// Returns an error if the file cannot be read, fails strict YAML/JSON decoding,
/// contains unknown fields, duplicate task IDs, missing dependencies, or dependency cycles.
pub fn load_backlog_file(path: &Path) -> ManifestResult<BacklogSpec> {
    if !path.is_file() {
        return Err(ManifestError::Validation(format!(
            "backlog file does not exist: {}",
            path.display()
        )));
    }
    let raw = parse_document_file(path)?;
    let spec: BacklogSpec = serde_json::from_value(raw).map_err(|err| {
        ManifestError::Validation(format!(
            "invalid backlog specification at {}: {err}",
            path.display()
        ))
    })?;
    validate_backlog_spec(&spec)?;
    Ok(spec)
}

/// Validate a [`BacklogSpec`] and verify its dependency graph is acyclic.
///
/// # Errors
///
/// Returns [`ManifestError::Validation`] if `backlog_id` or any `task.id` is invalid/duplicate,
/// `tasks` is empty, `manifest` and `workflow` conflict, a `depends_on` reference is unknown,
/// or a dependency cycle exists.
pub fn validate_backlog_spec(spec: &BacklogSpec) -> ManifestResult<()> {
    validate_backlog_identity("backlog_id", &spec.backlog_id)?;
    if spec.manifest.is_some() && spec.workflow.is_some() {
        return Err(ManifestError::Validation(
            "backlog cannot specify both `manifest` and `workflow`".to_owned(),
        ));
    }
    if let Some(m) = &spec.manifest
        && m.trim().is_empty()
    {
        return Err(ManifestError::Validation(
            "backlog `manifest` path must be non-empty".to_owned(),
        ));
    }
    if let Some(w) = &spec.workflow
        && w.trim().is_empty()
    {
        return Err(ManifestError::Validation(
            "backlog `workflow` name must be non-empty".to_owned(),
        ));
    }
    if spec.tasks.is_empty() {
        return Err(ManifestError::Validation(
            "backlog `tasks` must contain at least one task".to_owned(),
        ));
    }

    let mut seen_ids = BTreeSet::new();
    for task in &spec.tasks {
        validate_backlog_identity("task.id", &task.id)?;
        if !seen_ids.insert(task.id.as_str()) {
            return Err(ManifestError::Validation(format!(
                "backlog contains duplicate task id {:?}",
                task.id
            )));
        }
        let run_id = backlog_task_run_id(&spec.backlog_id, &task.id);
        if run_id.chars().count() > 512 {
            return Err(ManifestError::Validation(format!(
                "derived run_id for task {:?} exceeds 512 Unicode scalars",
                task.id
            )));
        }
        if task.manifest.is_some() && task.workflow.is_some() {
            return Err(ManifestError::Validation(format!(
                "backlog task {:?} cannot specify both `manifest` and `workflow`",
                task.id
            )));
        }
        if let Some(m) = &task.manifest
            && m.trim().is_empty()
        {
            return Err(ManifestError::Validation(format!(
                "backlog task {:?} has an empty `manifest` path",
                task.id
            )));
        }
        if let Some(w) = &task.workflow
            && w.trim().is_empty()
        {
            return Err(ManifestError::Validation(format!(
                "backlog task {:?} has an empty `workflow` name",
                task.id
            )));
        }
    }

    for task in &spec.tasks {
        let mut seen_deps = BTreeSet::new();
        for dep in &task.depends_on {
            if dep == &task.id {
                return Err(ManifestError::Validation(format!(
                    "backlog task {:?} cannot depend on itself",
                    task.id
                )));
            }
            if !seen_ids.contains(dep.as_str()) {
                return Err(ManifestError::Validation(format!(
                    "backlog task {:?} depends on unknown task {dep:?}",
                    task.id
                )));
            }
            if !seen_deps.insert(dep.as_str()) {
                return Err(ManifestError::Validation(format!(
                    "backlog task {:?} lists duplicate dependency {dep:?}",
                    task.id
                )));
            }
        }
    }

    let _ = topological_order(spec)?;
    Ok(())
}

/// Compute a deterministic topological execution order of task indices into `spec.tasks`,
/// preserving declaration order whenever multiple tasks are ready simultaneously.
///
/// # Errors
///
/// Returns [`ManifestError::Validation`] if the dependency graph contains a cycle or
/// an unknown dependency reference.
pub fn topological_order(spec: &BacklogSpec) -> ManifestResult<Vec<usize>> {
    let index_by_id: BTreeMap<&str, usize> = spec
        .tasks
        .iter()
        .enumerate()
        .map(|(idx, task)| (task.id.as_str(), idx))
        .collect();

    let n = spec.tasks.len();
    let mut in_degree = vec![0_usize; n];
    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); n];

    for (idx, task) in spec.tasks.iter().enumerate() {
        for dep_id in &task.depends_on {
            let Some(&dep_idx) = index_by_id.get(dep_id.as_str()) else {
                return Err(ManifestError::Validation(format!(
                    "backlog task {:?} depends on unknown task {dep_id:?}",
                    task.id
                )));
            };
            dependents[dep_idx].push(idx);
            in_degree[idx] += 1;
        }
    }

    // Min-heap / ordered set over task declaration indices ensures deterministic
    // tie-breaking that always preserves declaration order.
    let mut ready: BTreeSet<usize> = in_degree
        .iter()
        .enumerate()
        .filter_map(|(idx, &deg)| (deg == 0).then_some(idx))
        .collect();

    let mut order = Vec::with_capacity(n);
    while let Some(idx) = ready.pop_first() {
        order.push(idx);
        for &next in &dependents[idx] {
            in_degree[next] -= 1;
            if in_degree[next] == 0 {
                ready.insert(next);
            }
        }
    }

    if order.len() != n {
        let cycle_members: Vec<&str> = in_degree
            .iter()
            .enumerate()
            .filter_map(|(idx, &deg)| (deg > 0).then_some(spec.tasks[idx].id.as_str()))
            .collect();
        return Err(ManifestError::Validation(format!(
            "backlog dependency graph contains a cycle involving tasks: {}",
            cycle_members.join(", ")
        )));
    }

    Ok(order)
}

fn validate_backlog_identity(label: &str, value: &str) -> ManifestResult<()> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed != value {
        return Err(ManifestError::Validation(format!(
            "{label} must be non-empty without leading/trailing whitespace"
        )));
    }
    if value.chars().any(char::is_control) {
        return Err(ManifestError::Validation(format!(
            "{label} {value:?} must not contain control characters"
        )));
    }
    Ok(())
}
