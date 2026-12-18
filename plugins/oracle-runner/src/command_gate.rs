//! Deterministic external command-gate verifier (`oracle.verify_command`).
//!
//! Executes an explicit argv command inside an optional working directory (for example,
//! an isolated Git worktree staged by a coding-agent provider) with bounded stdout/stderr
//! capture and a hard wall-clock timeout, translating process outcomes into structured
//! `telic_core::CriterionVerdict` values.

use std::collections::BTreeMap;
use std::io::Read;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use telic_core::{CriterionVerdict, VerdictFingerprint};

/// Default command-gate check identifier.
pub const DEFAULT_COMMAND_GATE_CHECK_ID: &str = "oracle.command_gate";
/// Default command-gate wall-clock timeout in milliseconds (30 seconds).
pub const DEFAULT_COMMAND_GATE_TIMEOUT_MS: u64 = 30_000;
/// Maximum bytes captured per stream (`stdout` / `stderr`) to keep evidence bounded.
pub const MAX_COMMAND_OUTPUT_BYTES: usize = 64 * 1024;

/// Parsed input specification for `oracle.verify_command`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandGateSpec {
    /// Executable and arguments (`argv[0]` followed by arguments).
    pub command: Vec<String>,
    /// Optional working directory (for example, a staged Git worktree path).
    pub cwd: Option<String>,
    /// Optional extra environment variables merged into the child process.
    pub env: BTreeMap<String, String>,
    /// Wall-clock timeout in milliseconds.
    pub timeout_ms: u64,
    /// Stable check identifier used as the violation `law` name.
    pub check_id: String,
}

impl CommandGateSpec {
    /// Parse a [`CommandGateSpec`] from an `oracle.verify_command` component input object.
    ///
    /// Resolves `command`, `cwd`, `env`, `timeout_ms`, and `check_id` from top-level fields.
    /// When `cwd` is omitted, resolves `worktree_path` / `cwd` from:
    /// 1. `scope_envelope.candidate` (recommended when forwarding `$input` inside `Scope.criterion`),
    /// 2. top-level `candidate`, or
    /// 3. legacy double-nested `candidate.candidate` for backwards compatibility.
    #[must_use]
    pub fn from_input(input: &Value) -> Option<Self> {
        let resolved_candidate = extract_candidate_payload(input);

        let command_val = input
            .get("command")
            .or_else(|| resolved_candidate.and_then(|c| c.get("command")))?;
        let command: Vec<String> = command_val
            .as_array()?
            .iter()
            .map(|item| item.as_str().map(ToOwned::to_owned))
            .collect::<Option<Vec<_>>>()?;
        if command.is_empty() || command.iter().any(String::is_empty) {
            return None;
        }

        let cwd = input
            .get("cwd")
            .and_then(Value::as_str)
            .or_else(|| {
                resolved_candidate
                    .and_then(|c| c.get("worktree_path").or_else(|| c.get("cwd")))
                    .and_then(Value::as_str)
            })
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        let mut env = BTreeMap::new();
        if let Some(obj) = input.get("env").and_then(Value::as_object) {
            for (k, v) in obj {
                if let Some(s) = v.as_str() {
                    env.insert(k.clone(), s.to_owned());
                }
            }
        }

        let timeout_ms = input
            .get("timeout_ms")
            .and_then(Value::as_u64)
            .filter(|&ms| ms > 0)
            .unwrap_or(DEFAULT_COMMAND_GATE_TIMEOUT_MS);

        let check_id = input
            .get("check_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_COMMAND_GATE_CHECK_ID)
            .to_owned();

        Some(Self {
            command,
            cwd,
            env,
            timeout_ms,
            check_id,
        })
    }
}

/// Extract the candidate payload from a criterion component input object.
///
/// Supports `scope_envelope: { input, candidate, attempt }`, direct `candidate`,
/// and backwards-compatible unwrapping of accidentally double-nested `candidate.candidate`.
#[must_use]
pub fn extract_candidate_payload(input: &Value) -> Option<&Value> {
    if let Some(envelope) = input.get("scope_envelope") {
        return envelope.get("candidate").or(Some(envelope));
    }
    let candidate = input.get("candidate")?;
    if is_scope_envelope(candidate) {
        return candidate.get("candidate");
    }
    if candidate.get("worktree_path").is_none()
        && candidate.get("cwd").is_none()
        && let Some(inner) = candidate.get("candidate")
    {
        return Some(inner);
    }
    Some(candidate)
}

fn is_scope_envelope(value: &Value) -> bool {
    let Some(obj) = value.as_object() else {
        return false;
    };
    obj.contains_key("candidate")
        && obj.contains_key("input")
        && obj.get("attempt").is_some_and(Value::is_u64)
}

/// Run an external command gate and return a structured [`CriterionVerdict`].
#[must_use]
pub fn run_command_gate(input: &Value) -> CriterionVerdict {
    let Some(spec) = CommandGateSpec::from_input(input) else {
        return CriterionVerdict::Inconclusive {
            code: "invalid_command_gate_input".to_owned(),
            reason: "oracle.verify_command requires a non-empty `command` string array".to_owned(),
        };
    };

    let mut cmd = Command::new(&spec.command[0]);
    if spec.command.len() > 1 {
        cmd.args(&spec.command[1..]);
    }
    if let Some(cwd) = &spec.cwd {
        cmd.current_dir(cwd);
    }
    if !spec.env.is_empty() {
        cmd.envs(&spec.env);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) => {
            return CriterionVerdict::Inconclusive {
                code: "command_spawn_failed".to_owned(),
                reason: format!("failed to spawn {:?}: {err}", spec.command[0]),
            };
        }
    };

    let stdout_handle = child.stdout.take().map(spawn_bounded_reader);
    let stderr_handle = child.stderr.take().map(spawn_bounded_reader);

    let deadline = Instant::now() + Duration::from_millis(spec.timeout_ms);
    let exit_status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err("timeout");
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err("wait_failed");
            }
        }
    };

    let stdout_tail = join_reader(stdout_handle);
    let stderr_tail = join_reader(stderr_handle);

    match exit_status {
        Err("timeout") => CriterionVerdict::Inconclusive {
            code: "command_timed_out".to_owned(),
            reason: format!(
                "command {:?} exceeded timeout_ms={}",
                spec.command, spec.timeout_ms
            ),
        },
        Err(_) => CriterionVerdict::Inconclusive {
            code: "command_wait_failed".to_owned(),
            reason: format!("failed waiting for command {:?}", spec.command),
        },
        Ok(status) if status.success() => CriterionVerdict::Satisfied {
            evidence: json!({
                "check_id": spec.check_id,
                "command": spec.command,
                "cwd": spec.cwd,
                "exit_code": 0,
                "reached_states": ["state.command_gate_passed"],
                "stdout_tail": stdout_tail,
                "stderr_tail": stderr_tail,
            }),
        },
        Ok(status) => {
            let code = status.code().unwrap_or(-1);
            let failure_summary = first_diagnostic_line(&stderr_tail)
                .or_else(|| first_diagnostic_line(&stdout_tail))
                .unwrap_or_else(|| format!("exited_with_code_{code}"));
            let fingerprint = VerdictFingerprint {
                law: spec.check_id.clone(),
                checkpoint: format!("exit_code_{code}"),
                code: failure_summary.clone(),
            };
            CriterionVerdict::Violated {
                fingerprint,
                counterexample: json!({
                    "check_id": spec.check_id,
                    "command": spec.command,
                    "cwd": spec.cwd,
                    "exit_code": code,
                    "stdout_tail": stdout_tail,
                    "stderr_tail": stderr_tail,
                }),
                diagnostics: Some(failure_summary),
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

fn join_reader(handle: Option<thread::JoinHandle<String>>) -> String {
    handle.and_then(|h| h.join().ok()).unwrap_or_default()
}

fn first_diagnostic_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| {
            let mut truncated: String = line.chars().take(160).collect();
            if line.chars().count() > 160 {
                truncated.push_str("...");
            }
            truncated
        })
}
