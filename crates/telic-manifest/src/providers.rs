//! Built-in reference `PluginHost` providers wired automatically by `apply_manifest`.
//!
//! Each provider binds its own distinct `implementation_id` and advertises only its
//! declared components and effects, ensuring real multi-provider routing via
//! `AdmittedPluginRouter` and strict `independent_binding: true` enforcement.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use telic_core::{ReconciliationResolution, WorldOutcome};
use telic_oracle::OraclePlugin;
use telic_runtime::{
    AdmittedPluginRouter, ExecutionBinding, PLUGIN_VERSION, PluginEffect, PluginHost,
    PluginManifest, PluginOperation, PluginRequest, PluginResponse, RuntimeError, RuntimeResult,
};

use crate::error::{ManifestError, ManifestResult};
use crate::model::CompiledManifest;
use crate::subprocess::SubprocessPluginHost;

/// Shared observational sink recording effects actually dispatched during a run.
#[derive(Debug, Default, Clone)]
pub struct DispatchLedger {
    dispatched: Arc<Mutex<Vec<(String, String, Value)>>>,
}

impl DispatchLedger {
    /// Create a new empty dispatch ledger.
    pub fn new() -> Self {
        Self::default()
    }

    /// Record one dispatched effect `(operation, intent_id, input)`.
    pub fn record(&self, operation: String, intent_id: String, input: Value) {
        if let Ok(mut guard) = self.dispatched.lock() {
            guard.push((operation, intent_id, input));
        }
    }

    /// Return a snapshot of all dispatched effects.
    pub fn entries(&self) -> Vec<(String, String, Value)> {
        self.dispatched
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }
}

/// Build an [`AdmittedPluginRouter`] for a [`CompiledManifest`] using built-in providers.
///
/// # Errors
///
/// Returns an error if any selected provider has an unknown built-in kind or fails admission.
pub fn build_builtin_router(
    compiled: &CompiledManifest,
    ledger: &DispatchLedger,
) -> ManifestResult<AdmittedPluginRouter> {
    let mut providers: BTreeMap<String, Box<dyn PluginHost>> = BTreeMap::new();

    for descriptor in &compiled.binding.context.providers {
        let provider_id = &descriptor.provider_id;
        let impl_id = &descriptor.implementation.implementation_id;
        let revision = &descriptor.implementation.revision;

        if let Some(exec_spec) = compiled.provider_execs.get(provider_id) {
            providers.insert(
                provider_id.clone(),
                Box::new(SubprocessPluginHost::new(
                    provider_id.clone(),
                    exec_spec.clone(),
                    ledger.clone(),
                )),
            );
            continue;
        }

        let kind = compiled
            .provider_builtins
            .get(provider_id)
            .map_or_else(|| infer_builtin_kind(provider_id, impl_id), String::as_str);

        let host: Box<dyn PluginHost> = match kind {
            "oracle" => Box::new(OracleProviderAdapter::new(
                impl_id.clone(),
                revision.clone(),
                compiled
                    .binding
                    .components
                    .iter()
                    .filter(|(_, b)| &b.provider_id == provider_id)
                    .map(|(op, _)| op.clone())
                    .collect(),
            )),
            "state_machine" => Box::new(StateMachineCandidatePlugin::new(
                impl_id.clone(),
                revision.clone(),
                ledger.clone(),
            )),
            "coding_agent" => Box::new(CodingAgentPlugin::new(
                impl_id.clone(),
                revision.clone(),
                ledger.clone(),
            )),
            "self_hosting" => Box::new(SelfHostingPlugin::new(
                impl_id.clone(),
                revision.clone(),
                ledger.clone(),
            )),
            other => {
                return Err(ManifestError::Validation(format!(
                    "provider {provider_id:?} requested unknown built-in kind {other:?}"
                )));
            }
        };
        providers.insert(provider_id.clone(), host);
    }

    AdmittedPluginRouter::new(compiled.binding.clone(), providers).map_err(ManifestError::from)
}

fn infer_builtin_kind<'a>(provider_id: &str, impl_id: &str) -> &'a str {
    let combined = format!("{provider_id} {impl_id}").to_ascii_lowercase();
    if combined.contains("oracle") || combined.contains("verifier") {
        "oracle"
    } else if combined.contains("self-host")
        || combined.contains("self_host")
        || combined.contains("kernel")
    {
        "self_hosting"
    } else if combined.contains("coding")
        || combined.contains("agent")
        || combined.contains("patch")
    {
        "coding_agent"
    } else {
        "state_machine"
    }
}

/// Wrapper around `telic_oracle::OraclePlugin` matching the manifest's declared revision & ops.
struct OracleProviderAdapter {
    inner: OraclePlugin,
    implementation_id: String,
    revision: String,
    components: Vec<String>,
}

impl OracleProviderAdapter {
    fn new(implementation_id: String, revision: String, components: Vec<String>) -> Self {
        let inner = OraclePlugin::with_implementation_id(implementation_id.clone());
        Self {
            inner,
            implementation_id,
            revision,
            components,
        }
    }
}

impl PluginHost for OracleProviderAdapter {
    fn invoke(&mut self, request: PluginRequest) -> RuntimeResult<PluginResponse> {
        match request {
            PluginRequest::Describe => {
                let mut map = BTreeMap::new();
                for op in &self.components {
                    map.insert(
                        op.clone(),
                        PluginOperation {
                            implementation_revision: self.revision.clone(),
                        },
                    );
                }
                Ok(PluginResponse::Manifest {
                    manifest: PluginManifest {
                        plugin_version: PLUGIN_VERSION.to_owned(),
                        implementation_id: self.implementation_id.clone(),
                        components: map,
                        effects: BTreeMap::new(),
                    },
                })
            }
            other => self.inner.invoke(other),
        }
    }
}

/// Built-in candidate generator for the `oracle-verification` example.
struct StateMachineCandidatePlugin {
    implementation_id: String,
    revision: String,
    ledger: DispatchLedger,
}

impl StateMachineCandidatePlugin {
    fn new(implementation_id: String, revision: String, ledger: DispatchLedger) -> Self {
        Self {
            implementation_id,
            revision,
            ledger,
        }
    }
}

impl PluginHost for StateMachineCandidatePlugin {
    fn invoke(&mut self, request: PluginRequest) -> RuntimeResult<PluginResponse> {
        request.verify()?;
        match request {
            PluginRequest::Describe => {
                let mut components = BTreeMap::new();
                components.insert(
                    "state_machine.propose".to_owned(),
                    PluginOperation {
                        implementation_revision: self.revision.clone(),
                    },
                );
                let mut effects = BTreeMap::new();
                effects.insert(
                    "state_machine.publish".to_owned(),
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
            PluginRequest::Call { component, input } if component == "state_machine.propose" => {
                let attempt = extract_attempt(&input);
                let prior_count = extract_prior_verdicts(&input).len();
                let candidate = if attempt == 1 && prior_count == 0 {
                    // Attempt 1 intentionally proposes an underflow-buggy candidate so the
                    // Oracle rejects it with a shrunk counterexample.
                    json!({
                        "candidate_id": "ledger-v1-buggy",
                        "allow_underflow": true,
                        "stale_commit_seq": false,
                        "leak_pending_on_reset": false
                    })
                } else {
                    // Attempt 2 reads prior_verdicts and fixes the balance underflow guard.
                    json!({
                        "candidate_id": "ledger-v2-fixed",
                        "allow_underflow": false,
                        "stale_commit_seq": false,
                        "leak_pending_on_reset": false
                    })
                };
                Ok(PluginResponse::CallResult { value: candidate })
            }
            PluginRequest::PrepareEffect { .. } => Ok(PluginResponse::Prepared),
            PluginRequest::DispatchEffect {
                operation,
                intent_id,
                attempt,
                input,
            } => {
                self.ledger.record(operation, intent_id, input.clone());
                Ok(PluginResponse::EffectResult {
                    attempt,
                    outcome: WorldOutcome::Applied,
                    value: Some(json!({ "published": true })),
                })
            }
            PluginRequest::ReconcileEffect { attempt, .. } => {
                Ok(PluginResponse::ReconciliationResult {
                    attempt,
                    resolution: ReconciliationResolution::ResolvedApplied,
                    value: Some(json!({ "published": true })),
                })
            }
            PluginRequest::Call { component, .. } => Err(RuntimeError::plugin_defect(format!(
                "state_machine provider does not implement {component:?}"
            ))),
        }
    }
}

/// Built-in hermetic coding-agent provider for `verifiable-coding-agent`.
///
/// Attempt 1 proposes a buggy patch (`bounds_checked: false`) and stages `workspace.apply_patch`
/// (`on_scope_commit`). When the independent Oracle rejects Attempt 1, `on_scope_commit`
/// guarantees 0 writes occur. Attempt 2 inspects `attempt_ctx.prior_verdicts[0]` and emits
/// a repaired patch (`bounds_checked: true`) that satisfies all laws and commits once.
pub struct CodingAgentPlugin {
    implementation_id: String,
    revision: String,
    ledger: DispatchLedger,
}

impl CodingAgentPlugin {
    /// Construct a new coding agent plugin.
    pub fn new(implementation_id: String, revision: String, ledger: DispatchLedger) -> Self {
        Self {
            implementation_id,
            revision,
            ledger,
        }
    }
}

impl PluginHost for CodingAgentPlugin {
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
                let attempt = extract_attempt(&input);
                let prior = extract_prior_verdicts(&input);
                let saw_bounds_violation = prior.iter().any(|v| {
                    v.pointer("/fingerprint/law")
                        .and_then(Value::as_str)
                        .is_some_and(|law| law == "law.bounds_checked_parser")
                });

                let patch = if attempt == 1 && !saw_bounds_violation {
                    json!({
                        "patch_id": "patch-attempt-1",
                        "target_path": "src/parser.rs",
                        "bounds_checked": false,
                        "deterministic_sort": true,
                        "diff": "fn peek(buf: &[u8], i: usize) -> u8 { buf[i] }"
                    })
                } else {
                    json!({
                        "patch_id": "patch-attempt-2",
                        "target_path": "src/parser.rs",
                        "bounds_checked": true,
                        "deterministic_sort": true,
                        "repaired_from_prior_verdict": saw_bounds_violation,
                        "diff": "fn peek(buf: &[u8], i: usize) -> Option<u8> { buf.get(i).copied() }"
                    })
                };
                Ok(PluginResponse::CallResult { value: patch })
            }
            PluginRequest::PrepareEffect { .. } => Ok(PluginResponse::Prepared),
            PluginRequest::DispatchEffect {
                operation,
                intent_id,
                attempt,
                input,
            } => {
                self.ledger.record(operation, intent_id, input);
                Ok(PluginResponse::EffectResult {
                    attempt,
                    outcome: WorldOutcome::Applied,
                    value: Some(json!({ "applied": true })),
                })
            }
            PluginRequest::ReconcileEffect { attempt, .. } => {
                Ok(PluginResponse::ReconciliationResult {
                    attempt,
                    resolution: ReconciliationResolution::ResolvedApplied,
                    value: Some(json!({ "applied": true })),
                })
            }
            PluginRequest::Call { component, .. } => Err(RuntimeError::plugin_defect(format!(
                "coding_agent provider does not implement {component:?}"
            ))),
        }
    }
}

/// Built-in self-hosting Telic proposer provider for `self-hosting-telic`.
pub struct SelfHostingPlugin {
    implementation_id: String,
    revision: String,
    ledger: DispatchLedger,
}

impl SelfHostingPlugin {
    /// Construct a new self-hosting Telic proposer plugin.
    pub fn new(implementation_id: String, revision: String, ledger: DispatchLedger) -> Self {
        Self {
            implementation_id,
            revision,
            ledger,
        }
    }
}

impl PluginHost for SelfHostingPlugin {
    fn invoke(&mut self, request: PluginRequest) -> RuntimeResult<PluginResponse> {
        request.verify()?;
        match request {
            PluginRequest::Describe => {
                let mut components = BTreeMap::new();
                components.insert(
                    "telic_maintainer.propose_kernel_change".to_owned(),
                    PluginOperation {
                        implementation_revision: self.revision.clone(),
                    },
                );
                let mut effects = BTreeMap::new();
                effects.insert(
                    "repo.publish_candidate".to_owned(),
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
                if component == "telic_maintainer.propose_kernel_change" =>
            {
                let attempt = extract_attempt(&input);
                let prior = extract_prior_verdicts(&input);
                let saw_witness_violation = prior.iter().any(|v| {
                    v.pointer("/fingerprint/law")
                        .and_then(Value::as_str)
                        .is_some_and(|law| law == "law.smt_gate_soundness")
                });

                let candidate = if attempt == 1 && !saw_witness_violation {
                    json!({
                        "change_id": "kernel-change-1-unsafe",
                        "enforces_witness": false,
                        "ir_version": telic_core::IR_VERSION,
                        "deterministic_replay": true
                    })
                } else {
                    json!({
                        "change_id": "kernel-change-2-verified",
                        "enforces_witness": true,
                        "ir_version": telic_core::IR_VERSION,
                        "deterministic_replay": true,
                        "repaired_from_prior_verdict": saw_witness_violation
                    })
                };
                Ok(PluginResponse::CallResult { value: candidate })
            }
            PluginRequest::PrepareEffect { .. } => Ok(PluginResponse::Prepared),
            PluginRequest::DispatchEffect {
                operation,
                intent_id,
                attempt,
                input,
            } => {
                self.ledger.record(operation, intent_id, input);
                Ok(PluginResponse::EffectResult {
                    attempt,
                    outcome: WorldOutcome::Applied,
                    value: Some(json!({ "published_candidate": true })),
                })
            }
            PluginRequest::ReconcileEffect { attempt, .. } => {
                Ok(PluginResponse::ReconciliationResult {
                    attempt,
                    resolution: ReconciliationResolution::ResolvedApplied,
                    value: Some(json!({ "published_candidate": true })),
                })
            }
            PluginRequest::Call { component, .. } => Err(RuntimeError::plugin_defect(format!(
                "self_hosting provider does not implement {component:?}"
            ))),
        }
    }
}

fn extract_attempt(input: &Value) -> u64 {
    input
        .pointer("/attempt_ctx/attempt")
        .or_else(|| input.get("attempt"))
        .and_then(Value::as_u64)
        .unwrap_or(1)
}

fn extract_prior_verdicts(input: &Value) -> Vec<Value> {
    input
        .pointer("/attempt_ctx/prior_verdicts")
        .or_else(|| input.get("prior_verdicts"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// Helper to build a single-provider binding for tests.
#[allow(dead_code)]
pub fn single_binding(binding: &ExecutionBinding) -> &ExecutionBinding {
    binding
}
