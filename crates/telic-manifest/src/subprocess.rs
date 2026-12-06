//! External subprocess `PluginHost` speaking `telic.plugin/1` over canonical JSON stdin/stdout.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use telic_core::WorldOutcome;
use telic_runtime::{
    MAX_PLUGIN_MESSAGE_BYTES, PluginHost, PluginRequest, PluginResponse, RuntimeError,
    RuntimeResult, decode_plugin_response,
};

use crate::model::SubprocessProviderSpec;
use crate::providers::DispatchLedger;

const MAX_STDERR_BYTES: usize = 64 * 1024;

/// `PluginHost` backed by an external OS subprocess speaking `telic.plugin/1` over stdin/stdout.
pub struct SubprocessPluginHost {
    provider_id: String,
    spec: SubprocessProviderSpec,
    ledger: DispatchLedger,
}

impl SubprocessPluginHost {
    /// Construct a new subprocess host from a resolved [`SubprocessProviderSpec`].
    #[must_use]
    pub fn new(provider_id: String, spec: SubprocessProviderSpec, ledger: DispatchLedger) -> Self {
        Self {
            provider_id,
            spec,
            ledger,
        }
    }

    fn resolve_program(&self) -> PathBuf {
        let raw = &self.spec.command[0];
        if raw == "telic" {
            if let Some(env_bin) = std::env::var_os("TELIC_BIN")
                && !env_bin.is_empty()
            {
                let p = PathBuf::from(&env_bin);
                if p.is_file() {
                    return p;
                }
            }
            if let Ok(exe) = std::env::current_exe() {
                for dir in [exe.parent(), exe.parent().and_then(Path::parent)]
                    .into_iter()
                    .flatten()
                {
                    let candidate = dir.join("telic");
                    if candidate.is_file() {
                        return candidate;
                    }
                }
            }
        }
        PathBuf::from(raw)
    }
}

impl PluginHost for SubprocessPluginHost {
    #[allow(clippy::too_many_lines)]
    fn invoke(&mut self, request: PluginRequest) -> RuntimeResult<PluginResponse> {
        request.verify()?;

        let dispatch_meta = match &request {
            PluginRequest::DispatchEffect {
                operation,
                intent_id,
                input,
                ..
            } => Some((operation.clone(), intent_id.clone(), input.clone())),
            _ => None,
        };

        let payload = serde_json::to_vec(&request)
            .map_err(|err| RuntimeError::plugin_defect(format!("encode plugin request: {err}")))?;

        let program = self.resolve_program();
        let mut cmd = Command::new(&program);
        if self.spec.command.len() > 1 {
            cmd.args(&self.spec.command[1..]);
        }
        if let Some(cwd) = &self.spec.cwd {
            cmd.current_dir(cwd);
        }
        if !self.spec.env.is_empty() {
            cmd.envs(&self.spec.env);
        }
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|err| {
            RuntimeError::plugin_defect(format!(
                "provider {:?} failed to spawn {:?}: {err}",
                self.provider_id,
                program.display()
            ))
        })?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(&payload).map_err(|err| {
                RuntimeError::plugin_defect(format!(
                    "provider {:?} failed writing request to stdin: {err}",
                    self.provider_id
                ))
            })?;
        }

        let stdout_handle = child.stdout.take().map(|mut reader| {
            thread::spawn(move || {
                let mut buf = Vec::new();
                let _ = reader
                    .by_ref()
                    .take((MAX_PLUGIN_MESSAGE_BYTES as u64).saturating_add(1))
                    .read_to_end(&mut buf);
                buf
            })
        });
        let stderr_handle = child.stderr.take().map(|mut reader| {
            thread::spawn(move || {
                let mut buf = Vec::new();
                let _ = reader
                    .by_ref()
                    .take(MAX_STDERR_BYTES as u64)
                    .read_to_end(&mut buf);
                String::from_utf8_lossy(&buf).into_owned()
            })
        });

        let deadline = Instant::now() + Duration::from_millis(self.spec.timeout_ms);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(RuntimeError::plugin_defect(format!(
                            "provider {:?} timed out after {}ms",
                            self.provider_id, self.spec.timeout_ms
                        )));
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                Err(err) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(RuntimeError::plugin_defect(format!(
                        "provider {:?} wait failed: {err}",
                        self.provider_id
                    )));
                }
            }
        };

        let stdout_bytes = stdout_handle
            .and_then(|h| h.join().ok())
            .unwrap_or_default();
        let stderr_text = stderr_handle
            .and_then(|h| h.join().ok())
            .unwrap_or_default();

        if !status.success() {
            return Err(RuntimeError::plugin_defect(format!(
                "provider {:?} exited with status {:?}: {}",
                self.provider_id,
                status.code(),
                stderr_text.trim()
            )));
        }

        if stdout_bytes.len() > MAX_PLUGIN_MESSAGE_BYTES {
            return Err(RuntimeError::plugin_defect(format!(
                "provider {:?} response exceeded MAX_PLUGIN_MESSAGE_BYTES",
                self.provider_id
            )));
        }

        let response = decode_plugin_response(&stdout_bytes)?;
        if let (
            Some((operation, intent_id, input)),
            PluginResponse::EffectResult {
                outcome: WorldOutcome::Applied,
                ..
            },
        ) = (dispatch_meta, &response)
        {
            self.ledger.record(operation, intent_id, input);
        }
        Ok(response)
    }
}
