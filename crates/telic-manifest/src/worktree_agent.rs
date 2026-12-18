//! Git-worktree-isolated coding-agent `PluginHost` for real repository self-hosting.
//!
//! During `Scope.body` (`coding_agent.propose_patch`), candidate edits are written only into
//! a detached `git worktree` under `<repo_root>/.git/telic-worktrees/<key-hash>-attempt-<k>`,
//! leaving `repo_root` completely untouched while an independent Oracle verifies the staged
//! worktree. External CLIs are executed strictly via `Command::new(&argv[0]).args(&argv[1..])`
//! with zero shell interpolation.
//!
//! Only when `Scope.criterion` returns `Satisfied` and the scope commits does Telic dispatch
//! `workspace.apply_patch` (`on_scope_commit`), which verifies `diff_sha256`, runs
//! `git apply --check` and `git apply --index`, atomically writes an idempotency receipt under
//! `.git/telic-applied/<sha256(intent_id)>.json`, and prunes temporary worktrees.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use telic_core::{ReconciliationResolution, WorldOutcome, canonical_bytes, sha256_bytes};
use telic_runtime::{
    EffectProviderAttempt, PLUGIN_VERSION, PluginEffect, PluginHost, PluginManifest,
    PluginOperation, PluginRequest, PluginResponse, RuntimeError, RuntimeResult,
    decode_strict_json_value,
};

/// Default implementation identity for [`WorktreeCodingAgentPlugin`].
pub const WORKTREE_AGENT_IMPLEMENTATION_ID: &str = "telic.plugin.worktree-coding-agent";
/// Default implementation revision for [`WorktreeCodingAgentPlugin`].
pub const WORKTREE_AGENT_REVISION: &str = "worktree-coding-agent-v1";
/// Default wall-clock timeout in milliseconds for external CLI execution (5 minutes).
pub const DEFAULT_WORKTREE_EXEC_TIMEOUT_MS: u64 = 300_000;
/// Maximum diagnostic stderr bytes captured from an external CLI process.
const MAX_EXEC_STDERR_BYTES: usize = 64 * 1024;

/// How the synthesized structured prompt is delivered to an external coding CLI.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PromptMode {
    /// Pipe the structured prompt directly to child `stdin`.
    #[default]
    Stdin,
    /// Write the structured prompt to a temporary file under `.git/telic-prompts/`
    /// and substitute the placeholder (default `{prompt_file}`) in `exec_argv`.
    File,
    /// Substitute the placeholder (default `{prompt}`) in `exec_argv` as a single argv token.
    Arg,
}

impl PromptMode {
    /// Parse a CLI prompt delivery mode (`"stdin"`, `"file"`, or `"arg"`).
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError`] when the value is not a recognized mode.
    pub fn parse(raw: &str) -> RuntimeResult<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "stdin" => Ok(Self::Stdin),
            "file" => Ok(Self::File),
            "arg" => Ok(Self::Arg),
            other => Err(RuntimeError::plugin_defect(format!(
                "unsupported prompt_mode {other:?}; expected \"stdin\", \"file\", or \"arg\""
            ))),
        }
    }

    /// Return the default placeholder token for this prompt delivery mode.
    #[must_use]
    pub const fn default_placeholder(self) -> &'static str {
        match self {
            Self::Stdin => "",
            Self::File => "{prompt_file}",
            Self::Arg => "{prompt}",
        }
    }
}

/// Vendor-neutral external command configuration for [`WorktreeCodingAgentPlugin`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeExecConfig {
    /// Explicit executable and arguments (`argv[0]` followed by arguments); never passed to `sh -c`.
    pub exec_argv: Vec<String>,
    /// How the synthesized prompt is delivered to the child process.
    pub prompt_mode: PromptMode,
    /// Optional placeholder token replaced in `exec_argv` for [`PromptMode::File`] or [`PromptMode::Arg`].
    pub prompt_placeholder: Option<String>,
    /// Wall-clock execution timeout in milliseconds.
    pub timeout_ms: u64,
}

impl WorktreeExecConfig {
    /// Validate that the execution configuration is non-empty and well-formed.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError`] if `exec_argv` is empty, contains empty arguments,
    /// has a zero timeout, or omits the required prompt placeholder in `File`/`Arg` mode.
    pub fn validate(&self) -> RuntimeResult<()> {
        if self.exec_argv.is_empty() || self.exec_argv.iter().any(String::is_empty) {
            return Err(RuntimeError::plugin_defect(
                "worktree exec_argv must be a non-empty list of non-empty strings",
            ));
        }
        if self.timeout_ms == 0 {
            return Err(RuntimeError::plugin_defect(
                "worktree exec timeout_ms must be >= 1",
            ));
        }
        if matches!(self.prompt_mode, PromptMode::File | PromptMode::Arg) {
            let placeholder = self.effective_placeholder();
            if placeholder.is_empty() {
                return Err(RuntimeError::plugin_defect(
                    "prompt_placeholder must be non-empty for file/arg prompt modes",
                ));
            }
            if !self.exec_argv.iter().any(|arg| arg.contains(placeholder)) {
                return Err(RuntimeError::plugin_defect(format!(
                    "exec_argv must contain prompt placeholder {placeholder:?} when prompt_mode is {:?}",
                    self.prompt_mode
                )));
            }
        }
        Ok(())
    }

    /// Return the effective placeholder token for substitution.
    #[must_use]
    pub fn effective_placeholder(&self) -> &str {
        self.prompt_placeholder
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.prompt_mode.default_placeholder())
    }
}

/// Real Git-worktree-isolated coding-agent plugin implementing `telic.plugin/1`.
pub struct WorktreeCodingAgentPlugin {
    implementation_id: String,
    revision: String,
    exec_config: Option<WorktreeExecConfig>,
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
            exec_config: None,
        }
    }

    /// Construct a new worktree coding-agent plugin with explicit identity, revision,
    /// and optional pinned external CLI execution configuration.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError`] if `exec_config` is `Some` and fails validation.
    pub fn with_config(
        implementation_id: impl Into<String>,
        revision: impl Into<String>,
        exec_config: Option<WorktreeExecConfig>,
    ) -> RuntimeResult<Self> {
        if let Some(ref cfg) = exec_config {
            cfg.validate()?;
        }
        Ok(Self {
            implementation_id: implementation_id.into(),
            revision: revision.into(),
            exec_config,
        })
    }

    #[allow(clippy::too_many_lines)]
    fn handle_propose_patch(&self, input: &Value) -> RuntimeResult<Value> {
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
        let base_sha = run_git(repo_root, &["rev-parse", "HEAD"])?
            .trim()
            .to_owned();
        let key_hash = derive_worktree_key_hash(input, task);

        let wt_dir = repo_path
            .join(".git")
            .join("telic-worktrees")
            .join(format!("{key_hash}-attempt-{attempt}"));

        remove_single_worktree(repo_root, &wt_dir);
        if let Some(parent) = wt_dir.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                RuntimeError::plugin_defect(format!("create worktree parent dir: {err}"))
            })?;
        }

        let add_output = Command::new("git")
            .args(["-C", repo_root, "worktree", "add", "--detach"])
            .arg(&wt_dir)
            .arg(&base_sha)
            .output()
            .map_err(|err| RuntimeError::plugin_defect(format!("git worktree add: {err}")))?;
        if !add_output.status.success() {
            return Err(RuntimeError::plugin_defect(format!(
                "git worktree add failed: {}",
                String::from_utf8_lossy(&add_output.stderr).trim()
            )));
        }

        let work_result = self.apply_candidate_or_exec(
            repo_root,
            &wt_dir,
            input,
            task,
            attempt,
            &base_sha,
            &key_hash,
            &prior_verdicts,
        );
        if let Err(err) = work_result {
            // Never leak a dirty/aborted worktree on external CLI failure or timeout.
            remove_single_worktree(repo_root, &wt_dir);
            return Err(err);
        }

        let wt_str = wt_dir.display().to_string();
        // Mark newly created non-ignored files intent-to-add so `git diff HEAD` captures
        // modifications, deletions, and newly added files while respecting `.gitignore`.
        run_git(&wt_str, &["add", "-N", "--", "."])?;
        let patch = run_git(&wt_str, &["diff", "--binary", "HEAD"])?;
        let changed_raw = run_git(&wt_str, &["diff", "--name-only", "HEAD"])?;
        let files_changed: Vec<String> = changed_raw
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        let diff_sha256 = format!("sha256:{}", sha256_bytes(patch.as_bytes()));

        Ok(json!({
            "attempt": attempt,
            "base_sha": base_sha,
            "repo_root": repo_root,
            "worktree_path": wt_str,
            "worktree_key": key_hash,
            "patch": patch,
            "diff_sha256": diff_sha256,
            "files_changed": files_changed,
            "prior_verdict_count": prior_verdicts.len(),
        }))
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_candidate_or_exec(
        &self,
        repo_root: &str,
        wt_dir: &Path,
        input: &Value,
        task: &Value,
        attempt: u32,
        base_sha: &str,
        key_hash: &str,
        prior_verdicts: &[Value],
    ) -> RuntimeResult<()> {
        // 1. Optional deterministic candidate fixture files (used by hermetic examples/tests).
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
                    let target = safe_join_relative(wt_dir, rel_path)?;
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

        // 2. External CLI execution: prefer CLI-pinned `exec_config`, else per-call input override.
        let effective_exec = if let Some(pinned) = &self.exec_config {
            Some(pinned.clone())
        } else {
            parse_input_exec_config(input, task)?
        };

        if let Some(exec_cfg) = effective_exec {
            let prompt = synthesize_prompt(task, attempt, prior_verdicts);
            run_external_exec(
                repo_root,
                wt_dir,
                &exec_cfg,
                &prompt,
                attempt,
                base_sha,
                key_hash,
                prior_verdicts,
            )?;
        }

        Ok(())
    }

    #[allow(clippy::too_many_lines)]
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
            let existing = read_verified_receipt(&receipt, intent_id, Some(&actual_sha))?;
            let applied_files = existing
                .get("applied_files")
                .cloned()
                .unwrap_or_else(|| json!([]));
            return Ok(PluginResponse::EffectResult {
                attempt,
                outcome: WorldOutcome::Applied,
                value: Some(json!({
                    "applied": true,
                    "idempotent_replay": true,
                    "diff_sha256": actual_sha,
                    "applied_files": applied_files,
                    "receipt_path": receipt.display().to_string(),
                })),
            });
        }

        let base_sha = input
            .get("base_sha")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned)
            .or_else(|| {
                run_git(repo_root, &["rev-parse", "HEAD"])
                    .ok()
                    .map(|s| s.trim().to_owned())
            })
            .unwrap_or_default();
        let applied_files: Vec<String> = input
            .get("files_changed")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();

        if !patch.is_empty() {
            // Check patch cleanly before mutating working tree or index.
            run_git_apply(repo_root, &["apply", "--check", "-"], patch)?;
            run_git_apply(repo_root, &["apply", "--index", "-"], patch)?;
        }

        if let Some(parent) = receipt.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                RuntimeError::plugin_defect(format!("create receipt directory: {err}"))
            })?;
        }
        let receipt_body = serde_json::to_vec_pretty(&json!({
            "intent_id": intent_id,
            "attempt_id": attempt.attempt_id,
            "base_sha": base_sha,
            "diff_sha256": actual_sha,
            "applied": true,
            "applied_files": applied_files,
        }))
        .map_err(|err| RuntimeError::plugin_defect(err.to_string()))?;
        atomic_write_file(&receipt, &receipt_body)?;

        cleanup_worktrees(repo_root);

        Ok(PluginResponse::EffectResult {
            attempt,
            outcome: WorldOutcome::Applied,
            value: Some(json!({
                "applied": true,
                "idempotent_replay": false,
                "base_sha": base_sha,
                "diff_sha256": actual_sha,
                "applied_files": applied_files,
                "receipt_path": receipt.display().to_string(),
            })),
        })
    }

    fn handle_reconcile(
        intent_id: &str,
        attempt: EffectProviderAttempt,
        input: &Value,
    ) -> RuntimeResult<PluginResponse> {
        let Some(repo_root) = input.get("repo_root").and_then(Value::as_str) else {
            return Ok(PluginResponse::ReconciliationResult {
                attempt,
                resolution: ReconciliationResolution::ResolvedNotApplied,
                value: None,
            });
        };
        let expected_sha = input.get("diff_sha256").and_then(Value::as_str);
        let receipt = receipt_path(Path::new(repo_root), intent_id);
        if !receipt.is_file() {
            return Ok(PluginResponse::ReconciliationResult {
                attempt,
                resolution: ReconciliationResolution::ResolvedNotApplied,
                value: None,
            });
        }

        let parsed = read_verified_receipt(&receipt, intent_id, expected_sha)?;
        Ok(PluginResponse::ReconciliationResult {
            attempt,
            resolution: ReconciliationResolution::ResolvedApplied,
            value: Some(json!({
                "applied": true,
                "intent_id": intent_id,
                "diff_sha256": parsed.get("diff_sha256").cloned().unwrap_or(Value::Null),
                "base_sha": parsed.get("base_sha").cloned().unwrap_or(Value::Null),
                "applied_files": parsed.get("applied_files").cloned().unwrap_or_else(|| json!([])),
                "receipt_path": receipt.display().to_string(),
            })),
        })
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
                let value = self.handle_propose_patch(&input)?;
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
                Self::handle_reconcile(&intent_id, attempt, &input)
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

fn parse_input_exec_config(
    input: &Value,
    task: &Value,
) -> RuntimeResult<Option<WorktreeExecConfig>> {
    let raw_argv = input
        .get("exec_argv")
        .or_else(|| task.get("exec_argv"))
        .or_else(|| input.get("agent_command"))
        .or_else(|| task.get("agent_command"));
    let Some(arr) = raw_argv.and_then(Value::as_array) else {
        return Ok(None);
    };
    if arr.is_empty() {
        return Ok(None);
    }
    let argv: Vec<String> = arr
        .iter()
        .map(|v| v.as_str().map(ToOwned::to_owned))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| {
            RuntimeError::plugin_defect("exec_argv / agent_command entries must all be strings")
        })?;

    let prompt_mode = match input
        .get("prompt_mode")
        .or_else(|| task.get("prompt_mode"))
        .and_then(Value::as_str)
    {
        Some(raw) => PromptMode::parse(raw)?,
        None => PromptMode::Stdin,
    };
    let prompt_placeholder = input
        .get("prompt_placeholder")
        .or_else(|| task.get("prompt_placeholder"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let timeout_ms = input
        .get("timeout_ms")
        .or_else(|| task.get("timeout_ms"))
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_WORKTREE_EXEC_TIMEOUT_MS);

    let cfg = WorktreeExecConfig {
        exec_argv: argv,
        prompt_mode,
        prompt_placeholder,
        timeout_ms,
    };
    cfg.validate()?;
    Ok(Some(cfg))
}

/// Build a deterministic structured prompt combining the task goal, attempt number,
/// and any prior oracle counterexample verdicts.
fn synthesize_prompt(task: &Value, attempt: u32, prior_verdicts: &[Value]) -> String {
    let mut sections = Vec::new();
    sections.push(format!("Attempt: {attempt}"));

    if let Some(primary) = task
        .get("prompt")
        .or_else(|| task.get("goal"))
        .or_else(|| task.get("instructions"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        sections.push(format!("Task:\n{}", primary.trim()));
    } else {
        let task_json = serde_json::to_string_pretty(task).unwrap_or_else(|_| "{}".to_owned());
        sections.push(format!("Task:\n{task_json}"));
    }

    if !prior_verdicts.is_empty() {
        let verdicts_json =
            serde_json::to_string_pretty(prior_verdicts).unwrap_or_else(|_| "[]".to_owned());
        sections.push(format!(
            "Prior oracle verdicts to repair ({} failure(s)):\n{verdicts_json}",
            prior_verdicts.len()
        ));
    }

    sections.join("\n\n")
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn run_external_exec(
    repo_root: &str,
    wt_dir: &Path,
    cfg: &WorktreeExecConfig,
    prompt: &str,
    attempt: u32,
    base_sha: &str,
    key_hash: &str,
    prior_verdicts: &[Value],
) -> RuntimeResult<()> {
    let mut prompt_file_path: Option<PathBuf> = None;
    let resolved_argv: Vec<String> = match cfg.prompt_mode {
        PromptMode::Stdin => cfg.exec_argv.clone(),
        PromptMode::Arg => {
            let placeholder = cfg.effective_placeholder();
            cfg.exec_argv
                .iter()
                .map(|arg| arg.replace(placeholder, prompt))
                .collect()
        }
        PromptMode::File => {
            let prompt_dir = Path::new(repo_root).join(".git").join("telic-prompts");
            fs::create_dir_all(&prompt_dir).map_err(|err| {
                RuntimeError::plugin_defect(format!("create prompt directory: {err}"))
            })?;
            let path = prompt_dir.join(format!("{key_hash}-attempt-{attempt}.prompt.txt"));
            fs::write(&path, prompt).map_err(|err| {
                RuntimeError::plugin_defect(format!("write temp prompt file: {err}"))
            })?;
            let path_str = path.display().to_string();
            let placeholder = cfg.effective_placeholder();
            prompt_file_path = Some(path);
            cfg.exec_argv
                .iter()
                .map(|arg| arg.replace(placeholder, &path_str))
                .collect()
        }
    };

    let prior_json = serde_json::to_string(prior_verdicts).unwrap_or_else(|_| "[]".to_owned());
    let mut cmd = Command::new(&resolved_argv[0]);
    if resolved_argv.len() > 1 {
        cmd.args(&resolved_argv[1..]);
    }
    cmd.current_dir(wt_dir)
        .env("TELIC_WORKTREE_PATH", wt_dir)
        .env("TELIC_ATTEMPT", attempt.to_string())
        .env("TELIC_BASE_SHA", base_sha)
        .env("TELIC_PRIOR_VERDICTS_JSON", prior_json)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    if let Some(ref pfile) = prompt_file_path {
        cmd.env("TELIC_PROMPT_FILE", pfile);
    }

    if cfg.prompt_mode == PromptMode::Stdin {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let exec_result = (|| -> RuntimeResult<()> {
        let mut child = cmd.spawn().map_err(|err| {
            RuntimeError::plugin_defect(format!(
                "failed to spawn external coding agent {:?}: {err}",
                resolved_argv[0]
            ))
        })?;
        let child_pid = child.id();

        if cfg.prompt_mode == PromptMode::Stdin
            && let Some(mut stdin) = child.stdin.take()
        {
            let prompt_bytes = prompt.as_bytes().to_vec();
            thread::spawn(move || {
                let _ = stdin.write_all(&prompt_bytes);
            });
        }

        let stderr_handle = child.stderr.take().map(|mut reader| {
            thread::spawn(move || {
                let mut buf = Vec::new();
                let _ = reader
                    .by_ref()
                    .take(MAX_EXEC_STDERR_BYTES as u64)
                    .read_to_end(&mut buf);
                String::from_utf8_lossy(&buf).into_owned()
            })
        });

        let deadline = Instant::now() + Duration::from_millis(cfg.timeout_ms);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) => {
                    if Instant::now() >= deadline {
                        kill_child_process_group(child_pid);
                        let _ = child.kill();
                        let _ = child.wait();
                        break Err(format!(
                            "external coding agent {:?} timed out after {}ms",
                            resolved_argv[0], cfg.timeout_ms
                        ));
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                Err(err) => {
                    kill_child_process_group(child_pid);
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err(format!("wait for external coding agent failed: {err}"));
                }
            }
        };

        let stderr_text = stderr_handle
            .and_then(|h| h.join().ok())
            .unwrap_or_default();

        match status {
            Ok(exit) if exit.success() => Ok(()),
            Ok(exit) => Err(RuntimeError::plugin_defect(format!(
                "external coding agent {:?} exited with status {:?}: {}",
                resolved_argv[0],
                exit.code(),
                stderr_text.trim()
            ))),
            Err(msg) => Err(RuntimeError::plugin_defect(msg)),
        }
    })();

    if let Some(pfile) = prompt_file_path {
        let _ = fs::remove_file(pfile);
    }

    exec_result
}

#[cfg(unix)]
fn kill_child_process_group(pid: u32) {
    use nix::sys::signal::{Signal, killpg};
    use nix::unistd::Pid;
    if let Ok(raw) = i32::try_from(pid)
        && raw > 0
    {
        let _ = killpg(Pid::from_raw(raw), Signal::SIGKILL);
    }
}

#[cfg(not(unix))]
fn kill_child_process_group(_pid: u32) {}

fn derive_worktree_key_hash(input: &Value, task: &Value) -> String {
    let explicit_key = input
        .get("worktree_key")
        .or_else(|| task.get("worktree_key"))
        .or_else(|| input.get("run_id"))
        .or_else(|| task.get("run_id"))
        .or_else(|| input.get("task_id"))
        .or_else(|| task.get("task_id"))
        .and_then(Value::as_str);

    let full = if let Some(key) = explicit_key {
        sha256_bytes(key.as_bytes())
    } else {
        let bytes = canonical_bytes(task).unwrap_or_default();
        sha256_bytes(&bytes)
    };
    full.chars().take(12).collect()
}

fn read_verified_receipt(
    receipt_path: &Path,
    expected_intent_id: &str,
    expected_diff_sha: Option<&str>,
) -> RuntimeResult<Value> {
    let bytes = fs::read(receipt_path).map_err(|err| {
        RuntimeError::plugin_defect(format!(
            "failed reading apply receipt {}: {err}",
            receipt_path.display()
        ))
    })?;
    let parsed = decode_strict_json_value(&bytes).map_err(|err| {
        RuntimeError::plugin_defect(format!(
            "corrupt apply receipt {}: {err}",
            receipt_path.display()
        ))
    })?;
    let stored_intent = parsed.get("intent_id").and_then(Value::as_str);
    if stored_intent != Some(expected_intent_id) {
        return Err(RuntimeError::plugin_defect(format!(
            "apply receipt intent_id mismatch in {}",
            receipt_path.display()
        )));
    }
    if parsed.get("applied").and_then(Value::as_bool) != Some(true) {
        return Err(RuntimeError::plugin_defect(format!(
            "apply receipt {} does not record applied=true",
            receipt_path.display()
        )));
    }
    if let Some(expected_sha) = expected_diff_sha
        && let Some(stored_sha) = parsed.get("diff_sha256").and_then(Value::as_str)
        && stored_sha != expected_sha
    {
        return Err(RuntimeError::plugin_defect(format!(
            "apply receipt diff_sha256 mismatch: stored {stored_sha}, expected {expected_sha}"
        )));
    }
    Ok(parsed)
}

fn atomic_write_file(dest: &Path, bytes: &[u8]) -> RuntimeResult<()> {
    let tmp = dest.with_extension("json.tmp");
    fs::write(&tmp, bytes)
        .map_err(|err| RuntimeError::plugin_defect(format!("write temp receipt: {err}")))?;
    fs::rename(&tmp, dest)
        .map_err(|err| RuntimeError::plugin_defect(format!("rename receipt into place: {err}")))?;
    Ok(())
}

fn run_git_apply(repo_root: &str, args: &[&str], patch: &str) -> RuntimeResult<()> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| RuntimeError::plugin_defect(format!("spawn git {args:?}: {err}")))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(patch.as_bytes())
            .map_err(|err| RuntimeError::plugin_defect(format!("write git {args:?}: {err}")))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|err| RuntimeError::plugin_defect(format!("wait git {args:?}: {err}")))?;
    if !out.status.success() {
        return Err(RuntimeError::plugin_defect(format!(
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(())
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

fn remove_single_worktree(repo_root: &str, wt_dir: &Path) {
    if wt_dir.exists() {
        let _ = Command::new("git")
            .args(["-C", repo_root, "worktree", "remove", "--force"])
            .arg(wt_dir)
            .status();
        let _ = fs::remove_dir_all(wt_dir);
    }
    let _ = Command::new("git")
        .args(["-C", repo_root, "worktree", "prune"])
        .status();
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
