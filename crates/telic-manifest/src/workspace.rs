//! Workspace auto-discovery, strict config loading, local override merging,
//! and precedence resolution for `telic` CLI commands and programmatic callers.
//!
//! Discovery walks upward from a starting directory (default CWD or `-C`/`--chdir`)
//! and stops at the nearest `.git` boundary (file or directory) or filesystem root.
//! Within each directory, the candidate filenames checked are:
//! 1. `telic.workspace.yaml`
//! 2. `telic.workspace.yml`
//! 3. `telic.workspace.json`
//! 4. `telic/workspace.yaml`
//! 5. `telic/workspace.json`
//!
//! If more than one candidate exists in the same directory, discovery fails closed
//! with an explicit conflict error.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{ManifestError, ManifestResult};
use crate::yaml::parse_document_file;

/// Ordered relative candidate paths checked in each directory during upward discovery.
pub const WORKSPACE_CANDIDATES: [&str; 5] = [
    "telic.workspace.yaml",
    "telic.workspace.yml",
    "telic.workspace.json",
    "telic/workspace.yaml",
    "telic/workspace.json",
];

/// Local gitignored override candidate paths relative to the workspace root.
pub const LOCAL_OVERRIDE_CANDIDATES: [&str; 2] =
    [".telic/config.local.yaml", ".telic/config.local.json"];

/// Named workflow entry declared inside a workspace configuration file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceWorkflow {
    /// Manifest path relative to the workspace root (or absolute).
    pub manifest: String,
    /// Optional workflow classification (for example `"convergence"` or `"evolution"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Optional human-readable description of this workflow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Repository-level workspace configuration file (`telic.workspace.*` or `telic/workspace.*`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceConfig {
    /// Optional human-readable workspace name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    /// Optional default manifest path relative to the workspace root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest: Option<String>,
    /// Optional default named workflow key from [`Self::workflows`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_workflow: Option<String>,
    /// Named workflow manifest definitions keyed by workflow name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub workflows: BTreeMap<String, WorkspaceWorkflow>,
    /// Additional package search directories relative to the workspace root.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub package_dirs: Vec<String>,
    /// Optional local state directory relative to the workspace root (for example `".telic"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_dir: Option<String>,
    /// Optional durable store selector (`"memory"`, `"sqlite:<path>"`, `"dir:<path>"`, or bare path).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<String>,
    /// Optional alias for [`Self::store`]; cannot be combined with `store` in the same file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub durable_store: Option<String>,
    /// Extra environment variables injected into subprocess providers.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Optional non-semantic repository metadata.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, Value>,
}

/// Optional local gitignored workspace override (`.telic/config.local.yaml` or `.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalWorkspaceConfig {
    /// Optional override for `store`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<String>,
    /// Optional alias for [`Self::store`]; cannot be combined with `store` in the same file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub durable_store: Option<String>,
    /// Optional override for `state_dir`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_dir: Option<String>,
    /// Extra environment variables merged over repo workspace `env`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Optional replacement list for `package_dirs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package_dirs: Option<Vec<String>>,
    /// Optional override for `default_workflow`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_workflow: Option<String>,
}

/// Process environment inputs relevant to workspace resolution.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceEnv {
    /// `TELIC_WORKSPACE`: explicit workspace configuration path.
    pub workspace: Option<String>,
    /// `TELIC_STORE`: durable store override.
    pub store: Option<String>,
    /// `TELIC_MANIFEST`: manifest path override.
    pub manifest: Option<String>,
    /// `TELIC_PACKAGE_DIRS`: PATH-style list of package search directories.
    pub package_dirs: Option<String>,
}

impl WorkspaceEnv {
    /// Capture workspace-relevant `TELIC_*` variables from the current process environment.
    #[must_use]
    pub fn from_process() -> Self {
        let non_empty = |key: &str| {
            std::env::var(key)
                .ok()
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        Self {
            workspace: non_empty("TELIC_WORKSPACE"),
            store: non_empty("TELIC_STORE"),
            manifest: non_empty("TELIC_MANIFEST"),
            package_dirs: non_empty("TELIC_PACKAGE_DIRS"),
        }
    }
}

/// Explicit CLI-level overrides passed into workspace resolution.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceOverrides {
    /// Optional `-C` / `--chdir` starting directory.
    pub chdir: Option<PathBuf>,
    /// Optional explicit `--workspace <path>` file path.
    pub workspace: Option<PathBuf>,
    /// Optional explicit positional manifest path.
    pub manifest: Option<PathBuf>,
    /// Optional explicit `--workflow <name>` selector.
    pub workflow: Option<String>,
    /// Explicit `--package-dir <dir>` flags (override env/local/workspace when non-empty).
    pub package_dirs: Vec<PathBuf>,
    /// Optional explicit `--store <spec>` override.
    pub store: Option<String>,
}

/// Raw discovered workspace file paired with its resolved root directory.
#[derive(Debug, Clone, PartialEq)]
pub struct DiscoveredWorkspace {
    /// Absolute path to the workspace configuration file.
    pub config_path: PathBuf,
    /// Absolute path to the repository/workspace root directory.
    pub workspace_root: PathBuf,
    /// Optional absolute path to `.telic/config.local.{yaml,json}` if present.
    pub local_override_path: Option<PathBuf>,
    /// Parsed repository workspace configuration.
    pub config: WorkspaceConfig,
    /// Parsed local override configuration, if present.
    pub local_override: Option<LocalWorkspaceConfig>,
}

/// Fully merged workspace settings obeying strict precedence:
/// `CLI flags > TELIC_* env > .telic/config.local.* > repo workspace file`.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedWorkspace {
    /// Effective starting directory (`--chdir` if supplied, else CWD).
    pub start_dir: PathBuf,
    /// Path to the discovered or explicit workspace config file, if any.
    pub config_path: Option<PathBuf>,
    /// Path to the local override file, if loaded.
    pub local_override_path: Option<PathBuf>,
    /// Resolved workspace root directory (or `start_dir` if no workspace file exists).
    pub workspace_root: PathBuf,
    /// Optional workspace name.
    pub workspace_name: Option<String>,
    /// Resolved manifest path, if determined by CLI, env, workflow, or workspace defaults.
    pub manifest: Option<PathBuf>,
    /// Resolved workflow name when selected via `--workflow` or `default_workflow`.
    pub workflow_name: Option<String>,
    /// All workflows declared in the workspace file.
    pub workflows: BTreeMap<String, WorkspaceWorkflow>,
    /// Resolved package search directories.
    pub package_dirs: Vec<PathBuf>,
    /// Resolved local state directory, if configured.
    pub state_dir: Option<PathBuf>,
    /// Resolved durable store selector (`"memory"`, `"sqlite:<path>"`, or `"dir:<path>"`).
    pub store: Option<String>,
    /// Merged environment variables (`repo workspace` overlaid with `.telic/config.local.*`).
    pub env: BTreeMap<String, String>,
    /// Optional non-semantic workspace metadata.
    pub metadata: BTreeMap<String, Value>,
}

/// Discover a workspace configuration file by walking upward from `start_dir`,
/// stopping at the nearest `.git` boundary (file or directory) or filesystem root.
///
/// Returns `Ok(None)` when no workspace configuration file is found.
///
/// # Errors
///
/// Returns [`ManifestError::Validation`] if multiple candidate workspace files exist
/// in the same directory, or if a discovered workspace or local override file is invalid.
pub fn discover_workspace(start_dir: &Path) -> ManifestResult<Option<DiscoveredWorkspace>> {
    let start = absolutize_dir(start_dir)?;
    let mut current: Option<&Path> = Some(start.as_path());

    while let Some(dir) = current {
        let mut found: Vec<PathBuf> = Vec::new();
        for rel in WORKSPACE_CANDIDATES {
            let candidate = dir.join(rel);
            if candidate.is_file() {
                found.push(candidate);
            }
        }

        if found.len() > 1 {
            let paths: Vec<String> = found.iter().map(|p| p.display().to_string()).collect();
            return Err(ManifestError::Validation(format!(
                "conflicting workspace configuration files in {}: {} (keep only one)",
                dir.display(),
                paths.join(", ")
            )));
        }

        if let Some(config_path) = found.into_iter().next() {
            return load_workspace_file(&config_path).map(Some);
        }

        // Stop walking upward once we hit a `.git` boundary (either directory or worktree file).
        if dir.join(".git").exists() {
            return Ok(None);
        }

        current = dir.parent();
    }

    Ok(None)
}

/// Load an explicit workspace configuration file and any sibling `.telic/config.local.*` override.
///
/// # Errors
///
/// Returns an error if the file does not exist, fails strict YAML/JSON parsing,
/// violates `deny_unknown_fields`, or conflicts with multiple local override files.
pub fn load_workspace_file(config_path: &Path) -> ManifestResult<DiscoveredWorkspace> {
    if !config_path.is_file() {
        return Err(ManifestError::Validation(format!(
            "workspace configuration file does not exist: {}",
            config_path.display()
        )));
    }
    let abs_config =
        std::fs::canonicalize(config_path).unwrap_or_else(|_| config_path.to_path_buf());
    let workspace_root = derive_workspace_root(&abs_config)?;

    let raw = parse_document_file(&abs_config)?;
    let config: WorkspaceConfig = serde_json::from_value(raw).map_err(|err| {
        ManifestError::Validation(format!(
            "invalid workspace configuration at {}: {err}",
            abs_config.display()
        ))
    })?;
    validate_workspace_config(&config, &abs_config)?;

    let (local_override_path, local_override) = load_local_override(&workspace_root)?;

    Ok(DiscoveredWorkspace {
        config_path: abs_config,
        workspace_root,
        local_override_path,
        config,
        local_override,
    })
}

/// Resolve effective workspace configuration applying strict precedence:
/// `CLI flags > TELIC_* env > .telic/config.local.* > repo workspace file`.
///
/// # Errors
///
/// Returns an error when explicit `--workspace` or `TELIC_WORKSPACE` points to a missing
/// or invalid file, when conflicting workspace files exist in the same directory,
/// when both positional manifest and `--workflow` are given, or when a named workflow
/// cannot be found.
#[allow(clippy::too_many_lines)]
pub fn resolve_workspace(
    overrides: &WorkspaceOverrides,
    env: &WorkspaceEnv,
) -> ManifestResult<ResolvedWorkspace> {
    let start_dir = match &overrides.chdir {
        Some(dir) => {
            if !dir.is_dir() {
                return Err(ManifestError::Validation(format!(
                    "--chdir directory does not exist: {}",
                    dir.display()
                )));
            }
            absolutize_dir(dir)?
        }
        None => std::env::current_dir()?,
    };

    if overrides.manifest.is_some() && overrides.workflow.is_some() {
        return Err(ManifestError::Validation(
            "cannot specify both a positional manifest path and --workflow".to_owned(),
        ));
    }

    let discovered = if let Some(explicit) = &overrides.workspace {
        let resolved = resolve_against(&start_dir, explicit);
        Some(load_workspace_file(&resolved)?)
    } else if let Some(env_ws) = &env.workspace {
        let resolved = resolve_against(&start_dir, Path::new(env_ws));
        Some(load_workspace_file(&resolved)?)
    } else {
        discover_workspace(&start_dir)?
    };

    let workspace_root = discovered
        .as_ref()
        .map_or_else(|| start_dir.clone(), |ws| ws.workspace_root.clone());

    let mut merged_env = BTreeMap::new();
    let mut workflows = BTreeMap::new();
    let mut workspace_name = None;
    let mut metadata = BTreeMap::new();
    let mut ws_manifest_rel: Option<String> = None;
    let mut ws_default_workflow: Option<String> = None;
    let mut ws_package_dirs: Vec<PathBuf> = Vec::new();
    let mut ws_state_dir: Option<PathBuf> = None;
    let mut ws_store: Option<String> = None;
    let mut config_path = None;
    let mut local_override_path = None;

    if let Some(ws) = discovered {
        config_path = Some(ws.config_path);
        local_override_path = ws.local_override_path;
        workspace_name = ws.config.workspace;
        workflows = ws.config.workflows;
        metadata = ws.config.metadata;
        ws_manifest_rel = ws.config.manifest;
        ws_default_workflow = ws.config.default_workflow;
        ws_package_dirs = ws
            .config
            .package_dirs
            .iter()
            .map(|p| resolve_against(&ws.workspace_root, Path::new(p)))
            .collect();
        ws_state_dir = ws
            .config
            .state_dir
            .as_deref()
            .map(|p| resolve_against(&ws.workspace_root, Path::new(p)));
        let repo_store_raw = ws.config.store.or(ws.config.durable_store);
        if let Some(raw_store) = repo_store_raw {
            ws_store = Some(normalize_store_spec(&raw_store, &ws.workspace_root)?);
        }
        merged_env.extend(ws.config.env);

        if let Some(local) = ws.local_override {
            if let Some(local_wf) = local.default_workflow {
                ws_default_workflow = Some(local_wf);
            }
            if let Some(local_dirs) = local.package_dirs {
                ws_package_dirs = local_dirs
                    .iter()
                    .map(|p| resolve_against(&ws.workspace_root, Path::new(p)))
                    .collect();
            }
            if let Some(local_state_dir) = local.state_dir {
                ws_state_dir = Some(resolve_against(
                    &ws.workspace_root,
                    Path::new(&local_state_dir),
                ));
            }
            if let Some(local_store_raw) = local.store.or(local.durable_store) {
                ws_store = Some(normalize_store_spec(&local_store_raw, &ws.workspace_root)?);
            }
            merged_env.extend(local.env);
        }

        if ws_store.is_none()
            && let Some(state_dir) = &ws_state_dir
        {
            ws_store = Some(format!(
                "sqlite:{}",
                state_dir.join("state.sqlite3").display()
            ));
        }
    }

    // Validate effective default_workflow if present (when no explicit manifest/workflow overrides it).
    if let Some(def_wf) = &ws_default_workflow
        && !workflows.contains_key(def_wf)
    {
        return Err(ManifestError::Validation(format!(
            "workspace default_workflow {def_wf:?} is not defined in `workflows`"
        )));
    }

    // Precedence for manifest & workflow:
    // CLI manifest > CLI --workflow > TELIC_MANIFEST > effective default_workflow > workspace manifest.
    let (manifest, workflow_name) = if let Some(cli_manifest) = &overrides.manifest {
        (Some(resolve_against(&start_dir, cli_manifest)), None)
    } else if let Some(cli_workflow) = &overrides.workflow {
        let wf = workflows.get(cli_workflow).ok_or_else(|| {
            if config_path.is_none() {
                ManifestError::Validation(format!(
                    "--workflow {cli_workflow:?} requested, but no workspace configuration was found"
                ))
            } else {
                let available: Vec<&str> = workflows.keys().map(String::as_str).collect();
                ManifestError::Validation(format!(
                    "unknown workflow {cli_workflow:?}; available workflows: [{}]",
                    available.join(", ")
                ))
            }
        })?;
        (
            Some(resolve_against(&workspace_root, Path::new(&wf.manifest))),
            Some(cli_workflow.clone()),
        )
    } else if let Some(env_manifest) = &env.manifest {
        (
            Some(resolve_against(&start_dir, Path::new(env_manifest))),
            None,
        )
    } else if let Some(def_wf) = &ws_default_workflow {
        let wf = workflows.get(def_wf).ok_or_else(|| {
            ManifestError::Validation(format!(
                "workspace default_workflow {def_wf:?} is not defined in `workflows`"
            ))
        })?;
        (
            Some(resolve_against(&workspace_root, Path::new(&wf.manifest))),
            Some(def_wf.clone()),
        )
    } else if let Some(manifest_rel) = ws_manifest_rel {
        (
            Some(resolve_against(&workspace_root, Path::new(&manifest_rel))),
            None,
        )
    } else {
        (None, None)
    };

    // Precedence for package_dirs:
    // CLI --package-dir > TELIC_PACKAGE_DIRS > local/workspace package_dirs.
    let package_dirs = if !overrides.package_dirs.is_empty() {
        overrides
            .package_dirs
            .iter()
            .map(|p| resolve_against(&start_dir, p))
            .collect()
    } else if let Some(env_dirs) = &env.package_dirs {
        std::env::split_paths(env_dirs)
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| resolve_against(&start_dir, &p))
            .collect()
    } else {
        ws_package_dirs
    };

    // Precedence for store:
    // CLI --store > TELIC_STORE > local override > repo workspace > state_dir default.
    let store = if let Some(cli_store) = &overrides.store {
        Some(normalize_store_spec(cli_store, &start_dir)?)
    } else if let Some(env_store) = &env.store {
        Some(normalize_store_spec(env_store, &start_dir)?)
    } else {
        ws_store
    };

    Ok(ResolvedWorkspace {
        start_dir,
        config_path,
        local_override_path,
        workspace_root,
        workspace_name,
        manifest,
        workflow_name,
        workflows,
        package_dirs,
        state_dir: ws_state_dir,
        store,
        env: merged_env,
        metadata,
    })
}

/// Normalize a store selector (`"memory"`, `"sqlite:<path>"`, `"dir:<path>"`, `"directory:<path>"`,
/// or bare file path) relative to `base_dir`.
///
/// Bare paths default to `sqlite:<resolved_path>`.
///
/// # Errors
///
/// Returns [`ManifestError::Validation`] if the selector or path segment is empty.
pub fn normalize_store_spec(raw: &str, base_dir: &Path) -> ManifestResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ManifestError::Validation(
            "store specification must be non-empty".to_owned(),
        ));
    }
    if trimmed == "memory" {
        return Ok("memory".to_owned());
    }
    if let Some(rest) = trimmed.strip_prefix("sqlite:") {
        if rest.trim().is_empty() {
            return Err(ManifestError::Validation(
                "sqlite: store specification requires a path".to_owned(),
            ));
        }
        let resolved = resolve_against(base_dir, Path::new(rest));
        return Ok(format!("sqlite:{}", resolved.display()));
    }
    if let Some(rest) = trimmed
        .strip_prefix("dir:")
        .or_else(|| trimmed.strip_prefix("directory:"))
    {
        if rest.trim().is_empty() {
            return Err(ManifestError::Validation(
                "dir: store specification requires a path".to_owned(),
            ));
        }
        let resolved = resolve_against(base_dir, Path::new(rest));
        return Ok(format!("dir:{}", resolved.display()));
    }
    let resolved = resolve_against(base_dir, Path::new(trimmed));
    Ok(format!("sqlite:{}", resolved.display()))
}

fn validate_workspace_config(config: &WorkspaceConfig, path: &Path) -> ManifestResult<()> {
    if config.store.is_some() && config.durable_store.is_some() {
        return Err(ManifestError::Validation(format!(
            "workspace configuration {} cannot specify both `store` and `durable_store`",
            path.display()
        )));
    }
    if let Some(manifest) = &config.manifest
        && manifest.trim().is_empty()
    {
        return Err(ManifestError::Validation(format!(
            "workspace configuration {} has an empty `manifest` path",
            path.display()
        )));
    }
    if let Some(state_dir) = &config.state_dir
        && state_dir.trim().is_empty()
    {
        return Err(ManifestError::Validation(format!(
            "workspace configuration {} has an empty `state_dir` path",
            path.display()
        )));
    }
    for (name, wf) in &config.workflows {
        if name.trim().is_empty() {
            return Err(ManifestError::Validation(format!(
                "workspace configuration {} contains an empty workflow name",
                path.display()
            )));
        }
        if wf.manifest.trim().is_empty() {
            return Err(ManifestError::Validation(format!(
                "workspace configuration {} workflow {name:?} has an empty `manifest` path",
                path.display()
            )));
        }
    }
    for dir in &config.package_dirs {
        if dir.trim().is_empty() {
            return Err(ManifestError::Validation(format!(
                "workspace configuration {} contains an empty `package_dirs` entry",
                path.display()
            )));
        }
    }
    Ok(())
}

fn load_local_override(
    workspace_root: &Path,
) -> ManifestResult<(Option<PathBuf>, Option<LocalWorkspaceConfig>)> {
    let mut found: Vec<PathBuf> = Vec::new();
    for rel in LOCAL_OVERRIDE_CANDIDATES {
        let candidate = workspace_root.join(rel);
        if candidate.is_file() {
            found.push(candidate);
        }
    }
    if found.len() > 1 {
        let paths: Vec<String> = found.iter().map(|p| p.display().to_string()).collect();
        return Err(ManifestError::Validation(format!(
            "conflicting local workspace override files: {} (keep only one)",
            paths.join(", ")
        )));
    }
    let Some(override_path) = found.into_iter().next() else {
        return Ok((None, None));
    };
    let raw = parse_document_file(&override_path)?;
    let local: LocalWorkspaceConfig = serde_json::from_value(raw).map_err(|err| {
        ManifestError::Validation(format!(
            "invalid local workspace override at {}: {err}",
            override_path.display()
        ))
    })?;
    if local.store.is_some() && local.durable_store.is_some() {
        return Err(ManifestError::Validation(format!(
            "local workspace override {} cannot specify both `store` and `durable_store`",
            override_path.display()
        )));
    }
    if let Some(dirs) = &local.package_dirs {
        for dir in dirs {
            if dir.trim().is_empty() {
                return Err(ManifestError::Validation(format!(
                    "local workspace override {} contains an empty `package_dirs` entry",
                    override_path.display()
                )));
            }
        }
    }
    Ok((Some(override_path), Some(local)))
}

fn derive_workspace_root(abs_config: &Path) -> ManifestResult<PathBuf> {
    let parent = abs_config.parent().ok_or_else(|| {
        ManifestError::Validation(format!(
            "workspace configuration path {} has no parent directory",
            abs_config.display()
        ))
    })?;
    let file_name = abs_config.file_name().and_then(OsStr::to_str);
    let in_telic_subdir = parent.file_name() == Some(OsStr::new("telic"))
        && matches!(
            file_name,
            Some("workspace.yaml" | "workspace.yml" | "workspace.json")
        );
    if in_telic_subdir {
        Ok(parent.parent().unwrap_or(parent).to_path_buf())
    } else {
        Ok(parent.to_path_buf())
    }
}

fn absolutize_dir(dir: &Path) -> ManifestResult<PathBuf> {
    if let Ok(canon) = std::fs::canonicalize(dir) {
        return Ok(canon);
    }
    if dir.is_absolute() {
        Ok(dir.to_path_buf())
    } else {
        Ok(std::env::current_dir()?.join(dir))
    }
}

fn resolve_against(base: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}
