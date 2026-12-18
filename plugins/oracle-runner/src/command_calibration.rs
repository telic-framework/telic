//! Command-level 4-state mutation calibration for repository gate oracles.
//!
//! Follows the `cargo-mutants` / `StrykerJS` fail-closed calibration contract:
//! 1. **Baseline Dry-Run First**: runs `gate_command` inside an isolated sandbox
//!    (detached Git worktree or filtered temp copy) and measures `baseline_ms`.
//!    If the baseline fails or times out, calibration aborts immediately with
//!    `baseline_failed` instead of falsely counting mutants as killed.
//! 2. **4-State Mutant Classification**: each declared mutant is applied in a fresh
//!    isolated sandbox and evaluated against `gate_command` under dynamic timeout
//!    `max(min_timeout_ms, ceil(baseline_ms * timeout_multiplier))` with process-group
//!    termination:
//!    - `unviable`: mutant failed to apply cleanly (e.g. patch mismatch or non-unique
//!      replacement target) — NEVER counted as `killed` and ALWAYS fails closed.
//!    - `survived`: gate command exited 0 despite the injected defect — fails closed.
//!    - `killed`: gate command exited non-zero, proving the gate catches the defect.
//!    - `timed_out`: gate command exceeded the dynamic timeout and was terminated cleanly.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};
use telic_runtime::{RuntimeError, RuntimeResult, decode_strict_json_value};
use tempfile::TempDir;

use crate::command_gate::{DEFAULT_COMMAND_GATE_TIMEOUT_MS, MAX_COMMAND_OUTPUT_BYTES};

/// Default dynamic timeout multiplier relative to `baseline_ms`.
pub const DEFAULT_CALIBRATION_TIMEOUT_MULTIPLIER: f64 = 5.0;
/// Default minimum mutant timeout floor in milliseconds.
pub const DEFAULT_CALIBRATION_MIN_TIMEOUT_MS: u64 = 10_000;

/// Exact single-match literal replacement mutation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MutantReplace {
    /// Relative path inside the repository sandbox.
    pub file: String,
    /// Exact literal substring to locate (must match uniquely, count == 1).
    pub find: String,
    /// Replacement literal text (must differ from `find`).
    pub replace: String,
}

/// Whole-file write mutation (for creating a defect file or forbidden tracked artifact).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MutantWriteFile {
    /// Relative path inside the repository sandbox.
    pub file: String,
    /// File contents written into the sandbox.
    pub content: String,
}

/// One declarative command-level calibration mutant specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandMutantSpec {
    /// Stable mutant identifier matching `policy.calibration_mutants` / `calibration_suites`.
    pub id: String,
    /// Optional human-readable description of the injected defect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Optional unified diff applied via `git apply`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch: Option<String>,
    /// Optional exact single-match literal replacement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replace: Option<MutantReplace>,
    /// Optional whole-file write mutation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write_file: Option<MutantWriteFile>,
}

impl CommandMutantSpec {
    /// Validate that `id` is non-empty and exactly one mutation payload is set.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError`] when `id` is empty or zero/multiple mutation payloads are present.
    pub fn validate(&self) -> RuntimeResult<()> {
        if self.id.trim().is_empty() {
            return Err(RuntimeError::plugin_defect(
                "calibration mutant spec `id` must be non-empty",
            ));
        }
        let kind_count = usize::from(self.patch.is_some())
            + usize::from(self.replace.is_some())
            + usize::from(self.write_file.is_some());
        if kind_count != 1 {
            return Err(RuntimeError::plugin_defect(format!(
                "calibration mutant {:?} must specify exactly one of `patch`, `replace`, or `write_file`",
                self.id
            )));
        }
        Ok(())
    }
}

/// Declarative calibration mutants file (`mutants.yaml` or `mutants.json`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandCalibrationFile {
    /// Optional default gate command argv executed for baseline and mutants.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gate_command: Vec<String>,
    /// Optional repository root path (relative paths resolve against the mutants file directory).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_root: Option<String>,
    /// Optional timeout multiplier relative to `baseline_ms` (default `5.0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_multiplier: Option<f64>,
    /// Optional minimum timeout floor in milliseconds (default `10_000`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_timeout_ms: Option<u64>,
    /// Declared command-level mutants.
    #[serde(default)]
    pub mutants: Vec<CommandMutantSpec>,
}

/// Runtime configuration bound to `telic plugin-serve oracle|command-oracle`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CommandCalibrationConfig {
    /// Optional pinned gate command argv (`--gate-argv` / `--gate-json`).
    pub gate_command: Vec<String>,
    /// Optional pinned repository root (`--repo-root`).
    pub repo_root: Option<PathBuf>,
    /// Optional path to a declarative mutants YAML/JSON file (`--mutants-file`).
    pub mutants_file: Option<PathBuf>,
    /// Optional dynamic timeout multiplier (`--timeout-multiplier`).
    pub timeout_multiplier: Option<f64>,
    /// Optional minimum timeout floor in milliseconds (`--min-timeout-ms`).
    pub min_timeout_ms: Option<u64>,
}

impl CommandCalibrationConfig {
    /// Returns `true` when any command-calibration or gate-command setting is configured.
    #[must_use]
    pub fn is_configured(&self) -> bool {
        !self.gate_command.is_empty()
            || self.mutants_file.is_some()
            || self.repo_root.is_some()
            || self.timeout_multiplier.is_some()
            || self.min_timeout_ms.is_some()
    }
}

/// 4-state command-level calibration report returned by `oracle.calibrate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandCalibrationReport {
    /// Mutants killed by a non-zero gate exit status.
    pub killed: Vec<String>,
    /// Mutants where the gate exited 0 despite the injected defect.
    pub survived: Vec<String>,
    /// Mutants where the gate exceeded the dynamic timeout and was terminated cleanly.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timed_out: Vec<String>,
    /// Mutants that could not be applied cleanly or spawned (never counted as `killed`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unviable: Vec<String>,
    /// Wall-clock duration in milliseconds of the clean baseline dry-run.
    pub baseline_ms: u64,
}

impl CommandCalibrationReport {
    /// Returns `true` when zero mutants survived and zero mutants were unviable.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.survived.is_empty() && self.unviable.is_empty()
    }
}

/// Load and strictly parse a YAML or JSON command calibration file.
///
/// # Errors
///
/// Returns [`RuntimeError`] if the file cannot be read, violates strict JSON/YAML
/// syntax (duplicate keys, tabs, anchors, tags, unknown fields), or has invalid mutant specs.
pub fn load_command_calibration_file(path: &Path) -> RuntimeResult<CommandCalibrationFile> {
    let raw = fs::read_to_string(path).map_err(|err| {
        RuntimeError::plugin_defect(format!(
            "failed reading calibration mutants file {}: {err}",
            path.display()
        ))
    })?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let value = if ext == "json" {
        decode_strict_json_value(raw.as_bytes()).map_err(|err| {
            RuntimeError::plugin_defect(format!(
                "invalid JSON calibration mutants file {}: {err}",
                path.display()
            ))
        })?
    } else {
        parse_strict_calibration_yaml(&raw).map_err(|err| {
            RuntimeError::plugin_defect(format!(
                "invalid YAML calibration mutants file {}: {err}",
                path.display()
            ))
        })?
    };

    let parsed: CommandCalibrationFile = serde_json::from_value(value).map_err(|err| {
        RuntimeError::plugin_defect(format!(
            "invalid calibration mutants schema in {}: {err}",
            path.display()
        ))
    })?;
    validate_calibration_file(&parsed)?;
    Ok(parsed)
}

fn validate_calibration_file(file: &CommandCalibrationFile) -> RuntimeResult<()> {
    if file.gate_command.iter().any(String::is_empty) {
        return Err(RuntimeError::plugin_defect(
            "calibration file `gate_command` entries must be non-empty",
        ));
    }
    if let Some(mult) = file.timeout_multiplier
        && (!mult.is_finite() || mult <= 0.0)
    {
        return Err(RuntimeError::plugin_defect(format!(
            "calibration file `timeout_multiplier` must be finite and > 0.0, got {mult:?}"
        )));
    }
    if let Some(min_ms) = file.min_timeout_ms
        && min_ms == 0
    {
        return Err(RuntimeError::plugin_defect(
            "calibration file `min_timeout_ms` must be >= 1",
        ));
    }
    let mut seen = BTreeSet::new();
    for mutant in &file.mutants {
        mutant.validate()?;
        if !seen.insert(mutant.id.as_str()) {
            return Err(RuntimeError::plugin_defect(format!(
                "calibration file contains duplicate mutant id {:?}",
                mutant.id
            )));
        }
    }
    Ok(())
}

/// Execute baseline dry-run + 4-state command-level mutation calibration.
///
/// # Errors
///
/// Returns [`RuntimeError`] on configuration errors, invalid mutant files, sandbox
/// materialization errors, or **when the clean baseline dry-run fails (`baseline_failed`)**.
#[allow(clippy::too_many_lines)]
pub fn run_command_calibration(
    config: &CommandCalibrationConfig,
    input: &Value,
) -> RuntimeResult<CommandCalibrationReport> {
    let input_mutants_file = input
        .get("mutants_file")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let mutants_file_path = config.mutants_file.clone().or(input_mutants_file);

    let (file_spec, file_dir) = if let Some(ref path) = mutants_file_path {
        let loaded = load_command_calibration_file(path)?;
        let parent = path.parent().map(Path::to_path_buf);
        (Some(loaded), parent)
    } else {
        (None, None)
    };

    // Resolve gate command: CLI config > input `gate_command`/`command` > mutants file.
    let gate_command = if !config.gate_command.is_empty() {
        config.gate_command.clone()
    } else if let Some(cmd) = extract_string_array(input, "gate_command")
        .or_else(|| extract_string_array(input, "command"))
    {
        cmd
    } else if let Some(ref spec) = file_spec
        && !spec.gate_command.is_empty()
    {
        spec.gate_command.clone()
    } else {
        return Err(RuntimeError::plugin_defect(
            "command calibration requires a non-empty `gate_command` (via --gate-argv, --gate-json, input, or mutants file)",
        ));
    };

    if gate_command.is_empty() || gate_command.iter().any(String::is_empty) {
        return Err(RuntimeError::plugin_defect(
            "command calibration `gate_command` entries must be non-empty",
        ));
    }

    // Resolve repo_root: CLI config > input `repo_root` > mutants file `repo_root` > CWD.
    let repo_root = if let Some(ref root) = config.repo_root {
        root.clone()
    } else if let Some(raw) = input
        .get("repo_root")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        PathBuf::from(raw)
    } else if let Some(ref spec) = file_spec
        && let Some(ref raw) = spec.repo_root
    {
        let p = PathBuf::from(raw);
        if p.is_absolute() {
            p
        } else if let Some(ref dir) = file_dir {
            dir.join(p)
        } else {
            p
        }
    } else {
        std::env::current_dir().map_err(|err| {
            RuntimeError::plugin_defect(format!("resolve current_dir for calibration: {err}"))
        })?
    };

    if !repo_root.is_dir() {
        return Err(RuntimeError::plugin_defect(format!(
            "calibration repo_root does not exist or is not a directory: {}",
            repo_root.display()
        )));
    }

    let timeout_multiplier = config
        .timeout_multiplier
        .or_else(|| input.get("timeout_multiplier").and_then(Value::as_f64))
        .or_else(|| file_spec.as_ref().and_then(|s| s.timeout_multiplier))
        .unwrap_or(DEFAULT_CALIBRATION_TIMEOUT_MULTIPLIER);
    if !timeout_multiplier.is_finite() || timeout_multiplier <= 0.0 {
        return Err(RuntimeError::plugin_defect(format!(
            "timeout_multiplier must be finite and > 0.0, got {timeout_multiplier:?}"
        )));
    }

    let min_timeout_ms = config
        .min_timeout_ms
        .or_else(|| input.get("min_timeout_ms").and_then(Value::as_u64))
        .or_else(|| file_spec.as_ref().and_then(|s| s.min_timeout_ms))
        .unwrap_or(DEFAULT_CALIBRATION_MIN_TIMEOUT_MS);
    if min_timeout_ms == 0 {
        return Err(RuntimeError::plugin_defect("min_timeout_ms must be >= 1"));
    }

    // Build mutant catalog from file + optional inline `mutants` array in input.
    let mut catalog: BTreeMap<String, CommandMutantSpec> = BTreeMap::new();
    let mut default_order: Vec<String> = Vec::new();
    if let Some(spec) = file_spec {
        for m in spec.mutants {
            default_order.push(m.id.clone());
            catalog.insert(m.id.clone(), m);
        }
    }
    if let Some(inline_mutants) = input.get("mutants").and_then(Value::as_array) {
        for val in inline_mutants {
            let m: CommandMutantSpec = serde_json::from_value(val.clone()).map_err(|err| {
                RuntimeError::plugin_defect(format!("invalid inline mutant spec: {err}"))
            })?;
            m.validate()?;
            if !catalog.contains_key(&m.id) {
                default_order.push(m.id.clone());
            }
            catalog.insert(m.id.clone(), m);
        }
    }

    let requested_ids: Vec<String> = input
        .get("calibration_mutants")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .filter(|v: &Vec<String>| !v.is_empty())
        .unwrap_or(default_order);

    // Step 1: Baseline dry-run first inside a clean isolated sandbox.
    let baseline_timeout_ms = min_timeout_ms.max(DEFAULT_COMMAND_GATE_TIMEOUT_MS);
    let baseline_sandbox = IsolatedSandbox::create(&repo_root)?;
    let baseline_outcome =
        run_gate_with_timeout(&gate_command, baseline_sandbox.cwd(), baseline_timeout_ms);
    drop(baseline_sandbox);

    let baseline_ms = match baseline_outcome {
        GateExecOutcome::Passed { elapsed_ms } => elapsed_ms,
        GateExecOutcome::Failed {
            exit_code,
            diagnostic,
        } => {
            return Err(RuntimeError::plugin_defect(format!(
                "baseline_failed: gate command {gate_command:?} exited with code {exit_code} on clean repo: {diagnostic}"
            )));
        }
        GateExecOutcome::TimedOut => {
            return Err(RuntimeError::plugin_defect(format!(
                "baseline_failed: gate command {gate_command:?} timed out after {baseline_timeout_ms}ms on clean repo"
            )));
        }
        GateExecOutcome::SpawnFailed(err) => {
            return Err(RuntimeError::plugin_defect(format!(
                "baseline_failed: failed spawning gate command {gate_command:?}: {err}"
            )));
        }
    };

    // Step 2: Compute dynamic mutant timeout floor.
    let mutant_timeout_ms =
        compute_mutant_timeout_ms(baseline_ms, timeout_multiplier, min_timeout_ms);

    // Step 3: Evaluate each requested mutant in its own fresh isolated sandbox.
    let mut killed = Vec::new();
    let mut survived = Vec::new();
    let mut timed_out = Vec::new();
    let mut unviable = Vec::new();

    for mutant_id in requested_ids {
        let Some(spec) = catalog.get(&mutant_id) else {
            unviable.push(mutant_id);
            continue;
        };

        let sandbox = IsolatedSandbox::create(&repo_root)?;
        if !apply_mutant_to_sandbox(sandbox.cwd(), spec) {
            unviable.push(mutant_id);
            continue;
        }

        match run_gate_with_timeout(&gate_command, sandbox.cwd(), mutant_timeout_ms) {
            GateExecOutcome::Passed { .. } => survived.push(mutant_id),
            GateExecOutcome::Failed { .. } => killed.push(mutant_id),
            GateExecOutcome::TimedOut => timed_out.push(mutant_id),
            GateExecOutcome::SpawnFailed(_) => unviable.push(mutant_id),
        }
    }

    Ok(CommandCalibrationReport {
        killed,
        survived,
        timed_out,
        unviable,
        baseline_ms,
    })
}

fn compute_mutant_timeout_ms(baseline_ms: u64, multiplier: f64, min_timeout_ms: u64) -> u64 {
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let scaled = ((baseline_ms as f64) * multiplier)
        .ceil()
        .clamp(1.0, (u64::MAX / 2) as f64) as u64;
    min_timeout_ms.max(scaled)
}

fn extract_string_array(input: &Value, key: &str) -> Option<Vec<String>> {
    let arr = input.get(key)?.as_array()?;
    let items: Option<Vec<String>> = arr
        .iter()
        .map(|v| v.as_str().map(ToOwned::to_owned))
        .collect();
    items.filter(|v| !v.is_empty())
}

enum GateExecOutcome {
    Passed { elapsed_ms: u64 },
    Failed { exit_code: i32, diagnostic: String },
    TimedOut,
    SpawnFailed(String),
}

fn run_gate_with_timeout(command: &[String], cwd: &Path, timeout_ms: u64) -> GateExecOutcome {
    let mut cmd = Command::new(&command[0]);
    if command.len() > 1 {
        cmd.args(&command[1..]);
    }
    cmd.current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let started = Instant::now();
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) => return GateExecOutcome::SpawnFailed(err.to_string()),
    };
    let child_pid = child.id();

    let stdout_handle = child.stdout.take().map(spawn_bounded_reader);
    let stderr_handle = child.stderr.take().map(spawn_bounded_reader);

    let deadline = started + Duration::from_millis(timeout_ms);
    let exit_status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    kill_process_group(child_pid);
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => {
                kill_process_group(child_pid);
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };

    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let stdout_tail = stdout_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr_tail = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    match exit_status {
        None => GateExecOutcome::TimedOut,
        Some(status) if status.success() => GateExecOutcome::Passed { elapsed_ms },
        Some(status) => {
            let exit_code = status.code().unwrap_or(-1);
            let diagnostic = stderr_tail
                .lines()
                .chain(stdout_tail.lines())
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("non-zero exit")
                .chars()
                .take(200)
                .collect();
            GateExecOutcome::Failed {
                exit_code,
                diagnostic,
            }
        }
    }
}

fn spawn_bounded_reader<R: Read + Send + 'static>(mut reader: R) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = reader
            .by_ref()
            .take(MAX_COMMAND_OUTPUT_BYTES as u64)
            .read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    })
}

#[cfg(unix)]
fn kill_process_group(pid: u32) {
    use nix::sys::signal::{Signal, killpg};
    use nix::unistd::Pid;
    if let Ok(raw) = i32::try_from(pid)
        && raw > 0
    {
        let _ = killpg(Pid::from_raw(raw), Signal::SIGKILL);
    }
}

#[cfg(not(unix))]
fn kill_process_group(_pid: u32) {}

fn apply_mutant_to_sandbox(sandbox_cwd: &Path, spec: &CommandMutantSpec) -> bool {
    if let Some(patch) = &spec.patch {
        return apply_patch_in_dir(sandbox_cwd, patch);
    }
    if let Some(rep) = &spec.replace {
        if rep.find.is_empty() || rep.find == rep.replace {
            return false;
        }
        let Some(target) = safe_join_relative(sandbox_cwd, &rep.file) else {
            return false;
        };
        let Ok(original) = fs::read_to_string(&target) else {
            return false;
        };
        // Exact single-match literal replacement: 0 or >1 occurrences -> unviable.
        if original.matches(&rep.find).count() != 1 {
            return false;
        }
        let mutated = original.replacen(&rep.find, &rep.replace, 1);
        return fs::write(&target, mutated).is_ok();
    }
    if let Some(wf) = &spec.write_file {
        let Some(target) = safe_join_relative(sandbox_cwd, &wf.file) else {
            return false;
        };
        if let Some(parent) = target.parent()
            && fs::create_dir_all(parent).is_err()
        {
            return false;
        }
        return fs::write(&target, &wf.content).is_ok();
    }
    false
}

fn apply_patch_in_dir(dir: &Path, patch: &str) -> bool {
    if patch.trim().is_empty() {
        return false;
    }
    for args in [&["apply", "--check", "-"][..], &["apply", "-"][..]] {
        let Ok(mut child) = Command::new("git")
            .args(args)
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            return false;
        };
        if let Some(mut stdin) = child.stdin.take()
            && stdin.write_all(patch.as_bytes()).is_err()
        {
            let _ = child.kill();
            let _ = child.wait();
            return false;
        }
        let Ok(status) = child.wait() else {
            return false;
        };
        if !status.success() {
            return false;
        }
    }
    true
}

fn safe_join_relative(root: &Path, rel: &str) -> Option<PathBuf> {
    let rel_path = Path::new(rel);
    if rel_path.as_os_str().is_empty() || rel_path.is_absolute() {
        return None;
    }
    for comp in rel_path.components() {
        if matches!(
            comp,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return None;
        }
    }
    Some(root.join(rel_path))
}

struct IsolatedSandbox {
    _tempdir: TempDir,
    work_cwd: PathBuf,
    git_cleanup: Option<(PathBuf, PathBuf)>,
}

impl IsolatedSandbox {
    fn create(repo_root: &Path) -> RuntimeResult<Self> {
        let tempdir = tempfile::tempdir().map_err(|err| {
            RuntimeError::plugin_defect(format!("create calibration sandbox tempdir: {err}"))
        })?;
        let wt_root = tempdir.path().join("sandbox");

        if let Some((git_toplevel, prefix)) = detect_git_repo(repo_root) {
            let add_out = Command::new("git")
                .arg("-C")
                .arg(&git_toplevel)
                .args(["worktree", "add", "--detach"])
                .arg(&wt_root)
                .arg("HEAD")
                .output()
                .map_err(|err| {
                    RuntimeError::plugin_defect(format!("git worktree add for calibration: {err}"))
                })?;
            if add_out.status.success() {
                let work_cwd = if prefix.is_empty() {
                    wt_root.clone()
                } else {
                    wt_root.join(prefix)
                };
                return Ok(Self {
                    _tempdir: tempdir,
                    work_cwd,
                    git_cleanup: Some((git_toplevel, wt_root)),
                });
            }
        }

        // Fallback for non-git directories (or git repos without a HEAD commit): filtered copy.
        copy_dir_filtered(repo_root, &wt_root).map_err(|err| {
            RuntimeError::plugin_defect(format!(
                "copy directory {} into calibration sandbox: {err}",
                repo_root.display()
            ))
        })?;
        Ok(Self {
            _tempdir: tempdir,
            work_cwd: wt_root,
            git_cleanup: None,
        })
    }

    fn cwd(&self) -> &Path {
        &self.work_cwd
    }
}

impl Drop for IsolatedSandbox {
    fn drop(&mut self) {
        if let Some((ref git_toplevel, ref wt_root)) = self.git_cleanup {
            let _ = Command::new("git")
                .arg("-C")
                .arg(git_toplevel)
                .args(["worktree", "remove", "--force"])
                .arg(wt_root)
                .status();
            let _ = Command::new("git")
                .arg("-C")
                .arg(git_toplevel)
                .args(["worktree", "prune"])
                .status();
        }
    }
}

fn detect_git_repo(dir: &Path) -> Option<(PathBuf, String)> {
    let head = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--verify", "HEAD"])
        .output()
        .ok()?;
    if !head.status.success() {
        return None;
    }
    let top_out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()?;
    if !top_out.status.success() {
        return None;
    }
    let toplevel = PathBuf::from(String::from_utf8_lossy(&top_out.stdout).trim());
    let prefix_out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--show-prefix"])
        .output()
        .ok()?;
    let prefix = if prefix_out.status.success() {
        String::from_utf8_lossy(&prefix_out.stdout)
            .trim()
            .trim_end_matches('/')
            .to_owned()
    } else {
        String::new()
    };
    Some((toplevel, prefix))
}

fn copy_dir_filtered(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        if matches!(
            name.to_str(),
            Some(".git" | "target" | "node_modules" | ".telic")
        ) {
            continue;
        }
        let src_path = entry.path();
        let dst_path = dst.join(&name);
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            copy_dir_filtered(&src_path, &dst_path)?;
        } else if file_type.is_file() {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Strict duplicate-rejecting YAML subset parser for calibration mutant files
// (supports nested mappings/lists, flow arrays/objects, finite floats, and
// literal `|` / `|-` block scalars for unified diff patches).
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct RawLine<'a> {
    number: usize,
    indent: usize,
    raw: &'a str,
    trimmed: &'a str,
}

/// Parse a strict YAML calibration mutant file into a canonical `serde_json::Value`.
///
/// Rejects tabs outside quotes, duplicate mapping keys, anchors/aliases (`&`, `*`, `<<`),
/// tags (`!`), and multi-document markers (`---`, `...`).
///
/// # Errors
///
/// Returns an error string describing the line number and syntax or strictness violation.
pub fn parse_strict_calibration_yaml(input: &str) -> Result<Value, String> {
    let mut raw_lines: Vec<RawLine<'_>> = Vec::new();
    for (idx, line) in input.lines().enumerate() {
        let stripped_cr = line.strip_suffix('\r').unwrap_or(line);
        let indent = stripped_cr.bytes().take_while(|b| *b == b' ').count();
        raw_lines.push(RawLine {
            number: idx + 1,
            indent,
            raw: stripped_cr,
            trimmed: stripped_cr[indent..].trim_end(),
        });
    }

    let mut cursor = 0_usize;
    skip_blanks_and_comments(&raw_lines, &mut cursor)?;
    if cursor >= raw_lines.len() {
        return Err("empty YAML document".to_owned());
    }
    let root_indent = raw_lines[cursor].indent;
    let value = parse_yaml_block(&raw_lines, &mut cursor, root_indent)?;
    skip_blanks_and_comments(&raw_lines, &mut cursor)?;
    if cursor < raw_lines.len() {
        return Err(format!(
            "line {}: unexpected trailing content",
            raw_lines[cursor].number
        ));
    }
    Ok(value)
}

fn skip_blanks_and_comments(lines: &[RawLine<'_>], cursor: &mut usize) -> Result<(), String> {
    while *cursor < lines.len() {
        let line = &lines[*cursor];
        let trimmed = line.trimmed;
        if trimmed.is_empty() || trimmed.starts_with('#') {
            *cursor += 1;
            continue;
        }
        if trimmed == "---"
            || trimmed.starts_with("--- ")
            || trimmed == "..."
            || trimmed.starts_with("... ")
        {
            return Err(format!(
                "line {}: multi-document YAML markers are forbidden",
                line.number
            ));
        }
        reject_unquoted_tabs(line.raw, line.number)?;
        break;
    }
    Ok(())
}

fn reject_unquoted_tabs(line: &str, line_no: usize) -> Result<(), String> {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for ch in line.chars() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '\t' => return Err(format!("line {line_no}: tabs are forbidden in YAML")),
            '"' => in_double = true,
            '\'' => in_single = true,
            '#' => break,
            _ => {}
        }
    }
    Ok(())
}

fn strip_inline_comment(s: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (idx, ch) in s.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '"' => in_double = true,
            '\'' => in_single = true,
            '#' if idx == 0 || s.as_bytes()[idx - 1] == b' ' => return s[..idx].trim_end(),
            _ => {}
        }
    }
    s.trim_end()
}

fn parse_yaml_block(
    lines: &[RawLine<'_>],
    cursor: &mut usize,
    indent: usize,
) -> Result<Value, String> {
    skip_blanks_and_comments(lines, cursor)?;
    if *cursor >= lines.len() {
        return Err("unexpected end of YAML input".to_owned());
    }
    let content = strip_inline_comment(lines[*cursor].trimmed);
    if content == "-" || content.starts_with("- ") {
        parse_yaml_sequence(lines, cursor, indent)
    } else {
        parse_yaml_mapping(lines, cursor, indent)
    }
}

fn parse_yaml_sequence(
    lines: &[RawLine<'_>],
    cursor: &mut usize,
    indent: usize,
) -> Result<Value, String> {
    let mut items = Vec::new();
    loop {
        skip_blanks_and_comments(lines, cursor)?;
        if *cursor >= lines.len() || lines[*cursor].indent < indent {
            break;
        }
        if lines[*cursor].indent > indent {
            return Err(format!(
                "line {}: unexpected indentation in sequence",
                lines[*cursor].number
            ));
        }
        let line = &lines[*cursor];
        let content = strip_inline_comment(line.trimmed);
        let rest = if content == "-" {
            ""
        } else if let Some(after) = content.strip_prefix("- ") {
            after.trim_start()
        } else {
            break;
        };
        let line_no = line.number;
        *cursor += 1;

        if rest.is_empty() {
            skip_blanks_and_comments(lines, cursor)?;
            if *cursor >= lines.len() || lines[*cursor].indent <= indent {
                items.push(Value::Null);
            } else {
                let child_indent = lines[*cursor].indent;
                items.push(parse_yaml_block(lines, cursor, child_indent)?);
            }
        } else if matches!(rest, "|" | "|-") {
            let text = parse_literal_block(lines, cursor, indent, rest == "|-")?;
            items.push(Value::String(text));
        } else if let Some((k, v_rest)) = split_mapping_entry(rest) {
            let mut map = Map::new();
            let item_indent = indent + 2;
            let key = parse_key(k, line_no)?;
            let val = parse_mapping_value(lines, cursor, v_rest, item_indent, line_no)?;
            map.insert(key, val);
            loop {
                skip_blanks_and_comments(lines, cursor)?;
                if *cursor >= lines.len() || lines[*cursor].indent < item_indent {
                    break;
                }
                if lines[*cursor].indent > item_indent {
                    return Err(format!(
                        "line {}: unexpected indentation in sequence mapping item",
                        lines[*cursor].number
                    ));
                }
                let next_content = strip_inline_comment(lines[*cursor].trimmed);
                let next_line_no = lines[*cursor].number;
                let Some((nk, nv_rest)) = split_mapping_entry(next_content) else {
                    return Err(format!(
                        "line {next_line_no}: expected 'key: value' mapping entry"
                    ));
                };
                let nkey = parse_key(nk, next_line_no)?;
                if map.contains_key(&nkey) {
                    return Err(format!(
                        "line {next_line_no}: duplicate mapping key {nkey:?}"
                    ));
                }
                *cursor += 1;
                let nval = parse_mapping_value(lines, cursor, nv_rest, item_indent, next_line_no)?;
                map.insert(nkey, nval);
            }
            items.push(Value::Object(map));
        } else {
            items.push(parse_scalar_or_flow(rest, line_no)?);
        }
    }
    Ok(Value::Array(items))
}

fn parse_yaml_mapping(
    lines: &[RawLine<'_>],
    cursor: &mut usize,
    indent: usize,
) -> Result<Value, String> {
    let mut map = Map::new();
    loop {
        skip_blanks_and_comments(lines, cursor)?;
        if *cursor >= lines.len() || lines[*cursor].indent < indent {
            break;
        }
        if lines[*cursor].indent > indent {
            return Err(format!(
                "line {}: unexpected indentation in mapping",
                lines[*cursor].number
            ));
        }
        let line = &lines[*cursor];
        let content = strip_inline_comment(line.trimmed);
        let line_no = line.number;
        let Some((k, v_rest)) = split_mapping_entry(content) else {
            return Err(format!(
                "line {line_no}: expected 'key: value' mapping entry"
            ));
        };
        let key = parse_key(k, line_no)?;
        if map.contains_key(&key) {
            return Err(format!("line {line_no}: duplicate mapping key {key:?}"));
        }
        *cursor += 1;
        let val = parse_mapping_value(lines, cursor, v_rest, indent, line_no)?;
        map.insert(key, val);
    }
    Ok(Value::Object(map))
}

fn parse_mapping_value(
    lines: &[RawLine<'_>],
    cursor: &mut usize,
    v_rest: &str,
    parent_indent: usize,
    line_no: usize,
) -> Result<Value, String> {
    let trimmed = v_rest.trim();
    if trimmed.is_empty() {
        skip_blanks_and_comments(lines, cursor)?;
        if *cursor >= lines.len() || lines[*cursor].indent <= parent_indent {
            Ok(Value::Null)
        } else {
            let child_indent = lines[*cursor].indent;
            parse_yaml_block(lines, cursor, child_indent)
        }
    } else if matches!(trimmed, "|" | "|-") {
        let text = parse_literal_block(lines, cursor, parent_indent, trimmed == "|-")?;
        Ok(Value::String(text))
    } else {
        parse_scalar_or_flow(trimmed, line_no)
    }
}

fn parse_literal_block(
    lines: &[RawLine<'_>],
    cursor: &mut usize,
    parent_indent: usize,
    strip_trailing_newline: bool,
) -> Result<String, String> {
    let mut block_indent: Option<usize> = None;
    let mut collected: Vec<String> = Vec::new();
    let mut trailing_blanks = 0_usize;

    while *cursor < lines.len() {
        let line = &lines[*cursor];
        if line.raw.trim().is_empty() {
            trailing_blanks += 1;
            *cursor += 1;
            continue;
        }
        let indent = line.indent;
        if indent <= parent_indent {
            break;
        }
        let target_indent = if let Some(bi) = block_indent {
            if indent < bi {
                return Err(format!(
                    "line {}: inconsistent indentation inside literal block scalar",
                    line.number
                ));
            }
            bi
        } else {
            block_indent = Some(indent);
            indent
        };
        for _ in 0..trailing_blanks {
            collected.push(String::new());
        }
        trailing_blanks = 0;
        collected.push(line.raw[target_indent..].to_owned());
        *cursor += 1;
    }

    let mut joined = collected.join("\n");
    if !strip_trailing_newline && !joined.is_empty() {
        joined.push('\n');
    }
    Ok(joined)
}

fn split_mapping_entry(s: &str) -> Option<(&str, &str)> {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (idx, ch) in s.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            continue;
        }
        match ch {
            '"' => in_double = true,
            '\'' => in_single = true,
            ':' => {
                let after = &s[idx + 1..];
                if after.is_empty() || after.starts_with(' ') {
                    return Some((s[..idx].trim(), after.trim_start()));
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_key(raw: &str, line_no: usize) -> Result<String, String> {
    if raw == "<<" {
        return Err(format!(
            "line {line_no}: YAML merge keys ('<<') are forbidden"
        ));
    }
    if raw.starts_with('&') || raw.starts_with('*') || raw.starts_with('!') {
        return Err(format!(
            "line {line_no}: YAML anchors, aliases, and tags are forbidden"
        ));
    }
    if raw.starts_with('"') || raw.starts_with('\'') {
        parse_quoted_string(raw, line_no)
    } else if raw.is_empty() {
        Err(format!("line {line_no}: empty mapping key"))
    } else {
        Ok(raw.to_owned())
    }
}

fn parse_scalar_or_flow(raw: &str, line_no: usize) -> Result<Value, String> {
    if raw.starts_with('&') || raw.starts_with('*') || raw.starts_with('!') {
        return Err(format!(
            "line {line_no}: YAML anchors, aliases, and tags are forbidden"
        ));
    }
    if raw.starts_with('[') || raw.starts_with('{') {
        return decode_strict_json_value(raw.as_bytes())
            .map_err(|err| format!("line {line_no}: invalid flow collection: {err}"));
    }
    if raw.starts_with('"') || raw.starts_with('\'') {
        return parse_quoted_string(raw, line_no).map(Value::String);
    }
    match raw {
        "null" | "~" => Ok(Value::Null),
        "true" => Ok(Value::Bool(true)),
        "false" => Ok(Value::Bool(false)),
        "yes" | "no" | "on" | "off" | "y" | "n" | "YES" | "NO" | "ON" | "OFF" => Err(format!(
            "line {line_no}: unquoted Norway boolean {raw:?} is forbidden; quote it as a string"
        )),
        _ => {
            if let Ok(i) = raw.parse::<i64>() {
                return Ok(Value::Number(Number::from(i)));
            }
            if let Ok(f) = raw.parse::<f64>()
                && f.is_finite()
                && let Some(num) = Number::from_f64(f)
            {
                return Ok(Value::Number(num));
            }
            Ok(Value::String(raw.to_owned()))
        }
    }
}

fn parse_quoted_string(raw: &str, line_no: usize) -> Result<String, String> {
    if raw.starts_with('"') {
        let val = decode_strict_json_value(raw.as_bytes())
            .map_err(|err| format!("line {line_no}: invalid double-quoted string: {err}"))?;
        val.as_str()
            .map(ToOwned::to_owned)
            .ok_or_else(|| format!("line {line_no}: expected string"))
    } else if raw.starts_with('\'') && raw.ends_with('\'') && raw.len() >= 2 {
        Ok(raw[1..raw.len() - 1].replace("''", "'"))
    } else {
        Err(format!("line {line_no}: unterminated quoted string"))
    }
}
