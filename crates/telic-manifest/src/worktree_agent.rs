//! Git-worktree-isolated coding-agent `PluginHost` for real repository self-hosting.
//!
//! During `Scope.body` (`coding_agent.propose_patch`), candidate edits are written only into
//! a detached `git worktree` under `<repo_root>/.git/telic-worktrees/`, leaving `repo_root`
//! completely untouched while an independent Oracle verifies the staged worktree.
//! Only when `Scope.criterion` returns `Satisfied` and the scope commits does Telic dispatch
//! `workspace.apply_patch` (`on_scope_commit`), which verifies `diff_sha256`, runs
//! `git apply --index`, writes an idempotency receipt under `.git/telic-applied/`, and
//! prunes temporary worktrees.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use telic_core::{ReconciliationResolution, WorldOutcome, sha256_bytes};
use telic_runtime::{
    EffectProviderAttempt, PLUGIN_VERSION, PluginEffect, PluginHost, PluginManifest,
    PluginOperation, PluginRequest, PluginResponse, RuntimeError, RuntimeResult,
};

/// Default implementation identity for [`WorktreeCodingAgentPlugin`].
pub const WORKTREE_AGENT_IMPLEMENTATION_ID: &str = "telic.plugin.worktree-coding-agent";
/// Default implementation revision for [`WorktreeCodingAgentPlugin`].
pub const WORKTREE_AGENT_REVISION: &str = "worktree-coding-agent-v1";

/// Real Git-worktree-isolated coding-agent plugin implementing `telic.plugin/1`.
pub struct WorktreeCodingAgentPlugin {
    implementation_id: String,
    revision: String,
}

impl Default for WorktreeCodingAgentPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl WorktreeCodingAgentPlugin {
    /// Construct a new worktree coding-agent plugin with default identity and revision.
    #[must_use]
    pub fn new() -> Self {
        Self::with_identity_and_revision(WORKTREE_AGENT_IMPLEMENTATION_ID, WORKTREE_AGENT_REVISION)
    }

    /// Construct a new worktree coding-agent plugin with explicit identity and revision.
    #[must_use]
    pub fn with_identity_and_revision(
        implementation_id: impl Into<String>,
        revision: impl Into<String>,
    ) -> Self {
        Self {
            implementation_id: implementation_id.into(),
            revision: revision.into(),
        }
    }

    #[allow(clippy::too_many_lines)]
    fn handle_propose_patch(input: &Value) -> RuntimeResult<Value> {
        let task = input.get("task").unwrap_or(input);
        let repo_root = input
            .get("repo_root")
            .or_else(|| task.get("repo_root"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                RuntimeError::plugin_defect("coding_agent.propose_patch requires `repo_root`")
            })?;
        let repo_path = PathBuf::from(repo_root);
        let attempt = extract_attempt(input);
        let prior_verdicts = extract_prior_verdicts(input);

        let wt_dir = repo_path
            .join(".git")
            .join("telic-worktrees")
            .join(format!("attempt-{attempt}"));

        if wt_dir.exists() {
            let _ = Command::new("git")
                .args(["-C", repo_root, "worktree", "remove", "--force"])
                .arg(&wt_dir)
                .status();
            let _ = fs::remove_dir_all(&wt_dir);
        }
        if let Some(parent) = wt_dir.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                RuntimeError::plugin_defect(format!("create worktree parent dir: {err}"))
            })?;
        }

        let add_output = Command::new("git")
            .args(["-C", repo_root, "worktree", "add", "--detach"])
            .arg(&wt_dir)
            .arg("HEAD")
            .output()
            .map_err(|err| RuntimeError::plugin_defect(format!("git worktree add: {err}")))?;
        if !add_output.status.success() {
            return Err(RuntimeError::plugin_defect(format!(
                "git worktree add failed: {}",
                String::from_utf8_lossy(&add_output.stderr).trim()
            )));
        }

        // Apply candidate edits inside the isolated worktree.
        if let Some(candidates) = input
            .get("candidates")
            .or_else(|| task.get("candidates"))
            .and_then(Value::as_array)
            && !candidates.is_empty()
        {
            let idx = usize::try_from(attempt.saturating_sub(1))
                .unwrap_or(0)
                .min(candidates.len().saturating_sub(1));
            let candidate = &candidates[idx];
            if let Some(files) = candidate.get("files").and_then(Value::as_object) {
                for (rel_path, content_val) in files {
                    let content = content_val.as_str().ok_or_else(|| {
                        RuntimeError::plugin_defect(format!(
                            "candidate file {rel_path:?} content must be a string"
                        ))
                    })?;
                    let target = safe_join_relative(&wt_dir, rel_path)?;
                    if let Some(parent) = target.parent() {
                        fs::create_dir_all(parent).map_err(|err| {
                            RuntimeError::plugin_defect(format!(
                                "create parent dir for {rel_path:?}: {err}"
                            ))
                        })?;
                    }
                    fs::write(&target, content).map_err(|err| {
                        RuntimeError::plugin_defect(format!(
                            "write worktree file {rel_path:?}: {err}"
                        ))
                    })?;
                }
            }
        }

        if let Some(agent_cmd) = input
            .get("agent_command")
            .or_else(|| task.get("agent_command"))
            .and_then(Value::as_array)
            && !agent_cmd.is_empty()
        {
            let argv: Vec<String> = agent_cmd
                .iter()
                .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                .collect();
            if argv.len() == agent_cmd.len() {
                let prior_json =
                    serde_json::to_string(&prior_verdicts).unwrap_or_else(|_| "[]".to_owned());
                let status = Command::new(&argv[0])
                    .args(&argv[1..])
                    .current_dir(&wt_dir)
                    .env("TELIC_WORKTREE_PATH", &wt_dir)
                    .env("TELIC_ATTEMPT", attempt.to_string())
                    .env("TELIC_PRIOR_VERDICTS_JSON", prior_json)
                    .status()
                    .map_err(|err| {
                        RuntimeError::plugin_defect(format!("spawn agent_command: {err}"))
                    })?;
                if !status.success() {
                    return Err(RuntimeError::plugin_defect(format!(
                        "agent_command exited with status {:?}",
                        status.code()
                    )));
                }
            }
        }

        let wt_str = wt_dir.display().to_string();
        run_git(&wt_str, &["add", "-A"])?;
        let patch = run_git(&wt_str, &["diff", "--cached", "--binary", "HEAD"])?;
        let changed_raw = run_git(&wt_str, &["diff", "--cached", "--name-only", "HEAD"])?;
        let files_changed: Vec<String> = changed_raw
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        let diff_sha256 = format!("sha256:{}", sha256_bytes(patch.as_bytes()));

        Ok(json!({
            "attempt": attempt,
            "repo_root": repo_root,
            "worktree_path": wt_str,
            "patch": patch,
            "diff_sha256": diff_sha256,
            "files_changed": files_changed,
            "prior_verdict_count": prior_verdicts.len(),
        }))
    }

    fn handle_apply_patch(
        intent_id: &str,
        attempt: EffectProviderAttempt,
        input: &Value,
    ) -> RuntimeResult<PluginResponse> {
        let repo_root = input
            .get("repo_root")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                RuntimeError::plugin_defect("workspace.apply_patch requires `repo_root`")
            })?;
        let patch = input
            .get("patch")
            .and_then(Value::as_str)
            .ok_or_else(|| RuntimeError::plugin_defect("workspace.apply_patch requires `patch`"))?;
        let expected_sha = input
            .get("diff_sha256")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                RuntimeError::plugin_defect("workspace.apply_patch requires `diff_sha256`")
            })?;

        let actual_sha = format!("sha256:{}", sha256_bytes(patch.as_bytes()));
        if actual_sha != expected_sha {
            return Err(RuntimeError::plugin_defect(format!(
                "patch digest mismatch: expected {expected_sha}, got {actual_sha}"
            )));
        }

        let receipt = receipt_path(Path::new(repo_root), intent_id);
        if receipt.is_file() {
            return Ok(PluginResponse::EffectResult {
                attempt,
                outcome: WorldOutcome::Applied,
                value: Some(json!({
                    "applied": true,
                    "idempotent_replay": true,
                    "diff_sha256": actual_sha,
                    "receipt_path": receipt.display().to_string(),
                })),
            });
        }

        if !patch.is_empty() {
            let mut child = Command::new("git")
                .args(["-C", repo_root, "apply", "--index", "-"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|err| RuntimeError::plugin_defect(format!("spawn git apply: {err}")))?;
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(patch.as_bytes()).map_err(|err| {
                    RuntimeError::plugin_defect(format!("write git apply: {err}"))
                })?;
            }
            let out = child
                .wait_with_output()
                .map_err(|err| RuntimeError::plugin_defect(format!("wait git apply: {err}")))?;
            if !out.status.success() {
                return Err(RuntimeError::plugin_defect(format!(
                    "git apply --index failed: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                )));
            }
        }

        if let Some(parent) = receipt.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                RuntimeError::plugin_defect(format!("create receipt directory: {err}"))
            })?;
        }
        let receipt_body = serde_json::to_vec_pretty(&json!({
            "intent_id": intent_id,
            "diff_sha256": actual_sha,
            "applied": true,
        }))
        .map_err(|err| RuntimeError::plugin_defect(err.to_string()))?;
        fs::write(&receipt, receipt_body)
            .map_err(|err| RuntimeError::plugin_defect(format!("write receipt: {err}")))?;

        cleanup_worktrees(repo_root);

        Ok(PluginResponse::EffectResult {
            attempt,
            outcome: WorldOutcome::Applied,
            value: Some(json!({
                "applied": true,
                "idempotent_replay": false,
                "diff_sha256": actual_sha,
                "receipt_path": receipt.display().to_string(),
            })),
        })
    }

    fn handle_reconcile(
        intent_id: &str,
        attempt: EffectProviderAttempt,
        input: &Value,
    ) -> PluginResponse {
        let Some(repo_root) = input.get("repo_root").and_then(Value::as_str) else {
            return PluginResponse::ReconciliationResult {
                attempt,
                resolution: ReconciliationResolution::ResolvedNotApplied,
                value: None,
            };
        };
        let receipt = receipt_path(Path::new(repo_root), intent_id);
        if receipt.is_file() {
            PluginResponse::ReconciliationResult {
                attempt,
                resolution: ReconciliationResolution::ResolvedApplied,
                value: Some(json!({
                    "applied": true,
                    "receipt_path": receipt.display().to_string(),
                })),
            }
        } else {
            PluginResponse::ReconciliationResult {
                attempt,
                resolution: ReconciliationResolution::ResolvedNotApplied,
                value: None,
            }
        }
    }
}

impl PluginHost for WorktreeCodingAgentPlugin {
    fn invoke(&mut self, request: PluginRequest) -> RuntimeResult<PluginResponse> {
        request.verify()?;
        match request {
            PluginRequest::Describe => {
                let mut components = BTreeMap::new();
                components.insert(
                    "coding_agent.propose_patch".to_owned(),
                    PluginOperation {
                        implementation_revision: self.revision.clone(),
                    },
                );
                let mut effects = BTreeMap::new();
                effects.insert(
                    "workspace.apply_patch".to_owned(),
                    PluginEffect {
                        implementation_revision: self.revision.clone(),
                        can_reconcile: true,
                    },
                );
                Ok(PluginResponse::Manifest {
                    manifest: PluginManifest {
                        plugin_version: PLUGIN_VERSION.to_owned(),
                        implementation_id: self.implementation_id.clone(),
                        components,
                        effects,
                    },
                })
            }
            PluginRequest::Call { component, input }
                if component == "coding_agent.propose_patch" =>
            {
                let value = Self::handle_propose_patch(&input)?;
                Ok(PluginResponse::CallResult { value })
            }
            PluginRequest::PrepareEffect { operation, .. }
                if operation == "workspace.apply_patch" =>
            {
                Ok(PluginResponse::Prepared)
            }
            PluginRequest::DispatchEffect {
                operation,
                intent_id,
                attempt,
                input,
            } if operation == "workspace.apply_patch" => {
                Self::handle_apply_patch(&intent_id, attempt, &input)
            }
            PluginRequest::ReconcileEffect {
                operation,
                intent_id,
                attempt,
                input,
                ..
            } if operation == "workspace.apply_patch" => {
                Ok(Self::handle_reconcile(&intent_id, attempt, &input))
            }
            PluginRequest::Call { component, .. } => Err(RuntimeError::plugin_defect(format!(
                "worktree coding agent does not implement component {component:?}"
            ))),
            PluginRequest::PrepareEffect { operation, .. }
            | PluginRequest::DispatchEffect { operation, .. }
            | PluginRequest::ReconcileEffect { operation, .. } => Err(RuntimeError::plugin_defect(
                format!("worktree coding agent does not implement effect {operation:?}"),
            )),
        }
    }
}

fn safe_join_relative(root: &Path, rel: &str) -> RuntimeResult<PathBuf> {
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        return Err(RuntimeError::plugin_defect(format!(
            "candidate path {rel:?} must be relative"
        )));
    }
    for comp in rel_path.components() {
        if matches!(
            comp,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return Err(RuntimeError::plugin_defect(format!(
                "candidate path {rel:?} escapes worktree root"
            )));
        }
    }
    Ok(root.join(rel_path))
}

fn receipt_path(repo_root: &Path, intent_id: &str) -> PathBuf {
    let hash = sha256_bytes(intent_id.as_bytes());
    repo_root
        .join(".git")
        .join("telic-applied")
        .join(format!("{hash}.json"))
}

fn cleanup_worktrees(repo_root: &str) {
    let wt_root = Path::new(repo_root).join(".git").join("telic-worktrees");
    if let Ok(entries) = fs::read_dir(&wt_root) {
        for entry in entries.flatten() {
            let path = entry.path();
            let _ = Command::new("git")
                .args(["-C", repo_root, "worktree", "remove", "--force"])
                .arg(&path)
                .status();
            let _ = fs::remove_dir_all(&path);
        }
    }
    let _ = fs::remove_dir_all(&wt_root);
    let _ = Command::new("git")
        .args(["-C", repo_root, "worktree", "prune"])
        .status();
}

fn run_git(cwd: &str, args: &[&str]) -> RuntimeResult<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(cwd)
        .args(args)
        .output()
        .map_err(|err| RuntimeError::plugin_defect(format!("git {args:?}: {err}")))?;
    if !output.status.success() {
        return Err(RuntimeError::plugin_defect(format!(
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn extract_attempt(input: &Value) -> u32 {
    input
        .get("attempt_ctx")
        .and_then(|ctx| ctx.get("attempt"))
        .or_else(|| input.get("attempt"))
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(1)
}

fn extract_prior_verdicts(input: &Value) -> Vec<Value> {
    input
        .get("attempt_ctx")
        .and_then(|ctx| ctx.get("prior_verdicts"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}
