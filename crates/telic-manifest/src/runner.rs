//! Manifest apply runner: calibration mutant survival gate, embedded & durable execution,
//! `min_reach` coverage check, and structured `ApplyReport` generation.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{Value, json};
use telic_core::{CriterionVerdict, CulminationWitness, Machine};
use telic_durable::{
    ClockObservationAuthority, DURABLE_CONTROL_VERSION, DurableBoundary, DurableCommand,
    DurableError, DurableResponse, DurableResult, DurableRuntimeControl, DurableStore,
    ExecutionClockAuthority, MemoryStore,
};
use telic_durable_protocol::{
    CLOCK_OBSERVATION_VERSION, ClockObservation, ClockObservationRef, ExecutionClaimRequest,
    clock_observation_id, execution_clock_scope,
};
use telic_oracle::{OracleConfig, builtin_driver, check_calibration_mutants};
use telic_runtime::{
    EmbeddedRuntime, ExecutionBindingAdmission, ExecutionOutcome, PLUGIN_VERSION, PluginHost,
    PluginRequest, PluginResponse,
};
use telic_store_sqlite::SqliteStore;

use crate::error::{ManifestError, ManifestResult};
use crate::model::{
    APPLY_REPORT_VERSION, ApplyOptions, ApplyReport, CompiledManifest, SubprocessProviderSpec,
};
use crate::providers::{DispatchLedger, build_builtin_router};
use crate::subprocess::SubprocessPluginHost;

/// Execute a [`CompiledManifest`] with calibration mutant survival gate and `min_reach` checks.
///
/// # Errors
///
/// Returns an error only on infrastructure/configuration failures (e.g., invalid store path or
/// unknown oracle driver). Semantic failures, surviving calibration mutants, or missed `min_reach`
/// tags are returned cleanly in [`ApplyReport`] with a non-`"completed"` outcome.
pub fn apply_manifest(
    compiled: &CompiledManifest,
    options: &ApplyOptions,
) -> ManifestResult<ApplyReport> {
    let ledger = DispatchLedger::new();
    apply_manifest_with_ledger(compiled, options, &ledger)
}

/// Same as [`apply_manifest`], exposing the [`DispatchLedger`] for tests and examples.
///
/// # Errors
///
/// Returns an error on infrastructure or configuration failures.
pub fn apply_manifest_with_ledger(
    compiled: &CompiledManifest,
    options: &ApplyOptions,
    ledger: &DispatchLedger,
) -> ManifestResult<ApplyReport> {
    let run_id = options
        .run_id
        .clone()
        .unwrap_or_else(|| format!("run:manifest:{}", compiled.sealed_plan.candidate.name));

    // Phase 1: Calibration mutant survival gate BEFORE executing the main Run.
    let (killed, survived) = run_calibration_gate(compiled)?;
    if !survived.is_empty() {
        return Ok(ApplyReport {
            report_version: APPLY_REPORT_VERSION.to_owned(),
            plan_id: compiled.plan_id.clone(),
            run_id,
            outcome: "calibration_failed".to_owned(),
            calibration_mutants_killed: killed,
            calibration_mutants_survived: survived.clone(),
            reached_states: Vec::new(),
            attempts: 0,
            witness: None,
            result: None,
            error: Some(format!(
                "calibration gate failed closed: {} surviving mutant(s): {}",
                survived.len(),
                survived.join(", ")
            )),
        });
    }

    // Phase 2: Execute the sealed Plan in embedded or durable mode.
    let effective_store = options
        .store_override
        .clone()
        .or_else(|| compiled.policy.store.clone());
    let use_durable = compiled.policy.mode == "durable" || effective_store.is_some();
    let input = if options.input.is_null() {
        json!({})
    } else {
        options.input.clone()
    };

    let exec = if use_durable {
        let target = effective_store.as_deref().unwrap_or("memory");
        execute_durable(compiled, &run_id, &input, target, ledger)?
    } else {
        execute_embedded(compiled, &run_id, &input, ledger)?
    };

    // Phase 3: Check `policy.min_reach` coverage against observed state tags.
    let mut reached_set: BTreeSet<String> = exec.reached_states.into_iter().collect();
    if let Some(witness) = &exec.witness
        && let CriterionVerdict::Satisfied { evidence } = &witness.verdict_value
        && let Some(states) = evidence.get("reached_states").and_then(Value::as_array)
    {
        for s in states.iter().filter_map(Value::as_str) {
            reached_set.insert(s.to_owned());
        }
    }
    let reached_states: Vec<String> = reached_set.iter().cloned().collect();

    let mut outcome = exec.outcome;
    let mut error = exec.error;

    if outcome == "completed" && !compiled.policy.min_reach.is_empty() {
        let missing: Vec<String> = compiled
            .policy
            .min_reach
            .iter()
            .filter(|req| !reached_set.contains(req.as_str()))
            .cloned()
            .collect();
        if !missing.is_empty() {
            "min_reach_failed".clone_into(&mut outcome);
            error = Some(format!(
                "policy.min_reach not satisfied; missing state tags: {}",
                missing.join(", ")
            ));
        }
    }

    Ok(ApplyReport {
        report_version: APPLY_REPORT_VERSION.to_owned(),
        plan_id: compiled.plan_id.clone(),
        run_id,
        outcome,
        calibration_mutants_killed: killed,
        calibration_mutants_survived: survived,
        reached_states,
        attempts: exec.attempts,
        witness: exec.witness,
        result: exec.result,
        error,
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExternalCalibrationReport {
    killed: Vec<String>,
    survived: Vec<String>,
}

fn run_calibration_gate(compiled: &CompiledManifest) -> ManifestResult<(Vec<String>, Vec<String>)> {
    if compiled.policy.calibration_mutants.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    if let Some(selected) = compiled.binding.components.get("oracle.calibrate")
        && let Some(exec_spec) = compiled.provider_execs.get(&selected.provider_id)
    {
        return run_external_calibration_gate(compiled, &selected.provider_id, exec_spec);
    }
    let driver_id = compiled
        .policy
        .oracle_driver
        .as_deref()
        .unwrap_or("oracle.state_machine");
    let driver = builtin_driver(driver_id).ok_or_else(|| {
        ManifestError::Validation(format!(
            "policy.oracle_driver {driver_id:?} is not a recognized built-in oracle driver"
        ))
    })?;
    let config = OracleConfig {
        seed: compiled.policy.seed,
        cases: compiled.policy.cases,
        max_steps: compiled.policy.max_steps,
        min_reach: Vec::new(),
        calibration_mutants: compiled.policy.calibration_mutants.clone(),
    };
    let report = check_calibration_mutants(driver.as_ref(), &driver.reference_candidate(), &config);
    Ok((report.killed, report.survived))
}

fn run_external_calibration_gate(
    compiled: &CompiledManifest,
    provider_id: &str,
    exec_spec: &SubprocessProviderSpec,
) -> ManifestResult<(Vec<String>, Vec<String>)> {
    let descriptor = compiled
        .binding
        .context
        .providers
        .iter()
        .find(|p| p.provider_id == provider_id)
        .ok_or_else(|| {
            ManifestError::Validation(format!(
                "oracle.calibrate provider {provider_id:?} not found in execution binding context"
            ))
        })?;

    let mut host = SubprocessPluginHost::new(
        provider_id.to_owned(),
        exec_spec.clone(),
        DispatchLedger::new(),
    );

    let describe_resp = host.invoke(PluginRequest::Describe)?;
    let PluginResponse::Manifest { manifest } = describe_resp else {
        return Err(ManifestError::Validation(format!(
            "external oracle.calibrate provider {provider_id:?} returned non-manifest Describe response: {describe_resp:?}"
        )));
    };
    if manifest.plugin_version != PLUGIN_VERSION {
        return Err(ManifestError::Validation(format!(
            "external oracle.calibrate provider {provider_id:?} advertised plugin_version {:?}; expected {PLUGIN_VERSION:?}",
            manifest.plugin_version
        )));
    }
    if manifest.implementation_id != descriptor.implementation.implementation_id {
        return Err(ManifestError::Validation(format!(
            "external oracle.calibrate provider {provider_id:?} advertised implementation_id {:?}; expected {:?}",
            manifest.implementation_id, descriptor.implementation.implementation_id
        )));
    }
    let advertised = manifest.components.get("oracle.calibrate").ok_or_else(|| {
        ManifestError::Validation(format!(
            "external oracle.calibrate provider {provider_id:?} Describe manifest missing component \"oracle.calibrate\""
        ))
    })?;
    if advertised.implementation_revision != descriptor.implementation.revision {
        return Err(ManifestError::Validation(format!(
            "external oracle.calibrate provider {provider_id:?} advertised revision {:?} for \"oracle.calibrate\"; expected {:?}",
            advertised.implementation_revision, descriptor.implementation.revision
        )));
    }

    let mut expected = BTreeSet::new();
    for mutant in &compiled.policy.calibration_mutants {
        if !expected.insert(mutant.as_str()) {
            return Err(ManifestError::Validation(format!(
                "policy.calibration_mutants contains duplicate mutant ID {mutant:?}"
            )));
        }
    }

    let mut input_map = serde_json::Map::new();
    input_map.insert(
        "calibration_mutants".to_owned(),
        json!(compiled.policy.calibration_mutants),
    );
    input_map.insert("cases".to_owned(), json!(compiled.policy.cases));
    if let Some(driver_id) = &compiled.policy.oracle_driver {
        input_map.insert("driver".to_owned(), json!(driver_id));
    }
    input_map.insert("max_steps".to_owned(), json!(compiled.policy.max_steps));
    input_map.insert("seed".to_owned(), json!(compiled.policy.seed));
    let input = Value::Object(input_map);

    let call_resp = host.invoke(PluginRequest::Call {
        component: "oracle.calibrate".to_owned(),
        input,
    })?;
    let PluginResponse::CallResult { value } = call_resp else {
        return Err(ManifestError::Validation(format!(
            "external oracle.calibrate provider {provider_id:?} returned non-CallResult response: {call_resp:?}"
        )));
    };

    let report: ExternalCalibrationReport = serde_json::from_value(value).map_err(|err| {
        ManifestError::Validation(format!(
            "external oracle.calibrate provider {provider_id:?} returned malformed calibration report: {err}"
        ))
    })?;

    validate_calibration_accounting(provider_id, &expected, &report)?;
    Ok((report.killed, report.survived))
}

fn validate_calibration_accounting(
    provider_id: &str,
    expected: &BTreeSet<&str>,
    report: &ExternalCalibrationReport,
) -> ManifestResult<()> {
    let mut killed = BTreeSet::new();
    for mutant in &report.killed {
        if !killed.insert(mutant.as_str()) {
            return Err(ManifestError::Validation(format!(
                "external oracle.calibrate provider {provider_id:?} reported duplicate killed mutant {mutant:?}"
            )));
        }
    }

    let mut survived = BTreeSet::new();
    for mutant in &report.survived {
        if !survived.insert(mutant.as_str()) {
            return Err(ManifestError::Validation(format!(
                "external oracle.calibrate provider {provider_id:?} reported duplicate survived mutant {mutant:?}"
            )));
        }
        if killed.contains(mutant.as_str()) {
            return Err(ManifestError::Validation(format!(
                "external oracle.calibrate provider {provider_id:?} reported mutant {mutant:?} in both killed and survived"
            )));
        }
    }

    let reported: BTreeSet<&str> = killed.union(&survived).copied().collect();
    if &reported != expected {
        let missing: Vec<&str> = expected.difference(&reported).copied().collect();
        let unexpected: Vec<&str> = reported.difference(expected).copied().collect();
        return Err(ManifestError::Validation(format!(
            "external oracle.calibrate provider {provider_id:?} mutant accounting mismatch (missing={missing:?}, unexpected={unexpected:?})"
        )));
    }

    Ok(())
}

struct ExecSummary {
    outcome: String,
    attempts: u32,
    witness: Option<CulminationWitness>,
    reached_states: Vec<String>,
    result: Option<Value>,
    error: Option<String>,
}

fn execute_embedded(
    compiled: &CompiledManifest,
    run_id: &str,
    input: &Value,
    ledger: &DispatchLedger,
) -> ManifestResult<ExecSummary> {
    let router = build_builtin_router(compiled, ledger)?;
    let mut runtime = EmbeddedRuntime::new(router, compiled.binding.clone())?;
    let outcome = runtime.execute(compiled.sealed_plan.clone(), input, run_id);

    let (attempts, witness, reached_states) = inspect_machine(runtime.machine(), run_id);

    match outcome {
        Ok(ExecutionOutcome::Completed { result }) => Ok(ExecSummary {
            outcome: "completed".to_owned(),
            attempts,
            witness,
            reached_states,
            result: Some(result.value),
            error: None,
        }),
        Ok(ExecutionOutcome::CulminationInconclusive { code, reason, .. }) => Ok(ExecSummary {
            outcome: "inconclusive".to_owned(),
            attempts,
            witness,
            reached_states,
            result: None,
            error: Some(format!("{code}: {reason}")),
        }),
        Ok(other) => Ok(ExecSummary {
            outcome: "failed".to_owned(),
            attempts,
            witness,
            reached_states,
            result: None,
            error: Some(format!("non-terminal embedded boundary: {other:?}")),
        }),
        Err(err) => Ok(ExecSummary {
            outcome: "failed".to_owned(),
            attempts,
            witness,
            reached_states,
            result: None,
            error: Some(err.to_string()),
        }),
    }
}

fn execute_durable(
    compiled: &CompiledManifest,
    run_id: &str,
    input: &Value,
    store_spec: &str,
    ledger: &DispatchLedger,
) -> ManifestResult<ExecSummary> {
    if store_spec == "memory" {
        let store = MemoryStore::new();
        execute_durable_with_store(compiled, run_id, input, store, ledger)
    } else if let Some(path) = store_spec.strip_prefix("sqlite:") {
        let store = SqliteStore::open(path, "manifest-apply")?;
        execute_durable_with_store(compiled, run_id, input, store, ledger)
    } else {
        Err(ManifestError::Validation(format!(
            "unsupported durable store spec {store_spec:?}; expected \"memory\" or \"sqlite:<path>\""
        )))
    }
}

fn execute_durable_with_store<S: DurableStore>(
    compiled: &CompiledManifest,
    run_id: &str,
    input: &Value,
    store: S,
    ledger: &DispatchLedger,
) -> ManifestResult<ExecSummary> {
    let router = build_builtin_router(compiled, ledger)?;
    let admission = ExecutionBindingAdmission::admit(router, compiled.binding.clone())?;
    let mut clock = DeterministicClock::new();
    let clock_ref = clock.issue_for_run(run_id, 1)?;
    let mut control = DurableRuntimeControl::open(store, admission, clock)?;

    let command = DurableCommand::StartRun {
        control_version: DURABLE_CONTROL_VERSION.to_owned(),
        run_id: run_id.to_owned(),
        candidate: compiled.sealed_plan.candidate.clone(),
        input: input.clone(),
        execution: ExecutionClaimRequest {
            owner: "driver:telic-manifest".to_owned(),
            clock: clock_ref,
            ttl: 60,
        },
    };

    let response = control.submit(command);
    let (mut store, _plugin) = control.into_parts();
    let (attempts, witness, reached_states) = match store.load_full_audit()? {
        Some(stored) => match Machine::restore(stored.state.machine) {
            Ok(machine) => inspect_machine(&machine, run_id),
            Err(_) => (0, None, Vec::new()),
        },
        None => (0, None, Vec::new()),
    };

    match response {
        Ok(DurableResponse::RunBoundary { boundary }) => match boundary {
            DurableBoundary::Completed { result } => Ok(ExecSummary {
                outcome: "completed".to_owned(),
                attempts,
                witness,
                reached_states,
                result: Some(result.value),
                error: None,
            }),
            DurableBoundary::CulminationInconclusive { code, reason, .. } => Ok(ExecSummary {
                outcome: "inconclusive".to_owned(),
                attempts,
                witness,
                reached_states,
                result: None,
                error: Some(format!("{code}: {reason}")),
            }),
            DurableBoundary::Failed { failure } => Ok(ExecSummary {
                outcome: "failed".to_owned(),
                attempts,
                witness,
                reached_states,
                result: None,
                error: Some(format!(
                    "{:?} ({}): {}",
                    failure.class, failure.code, failure.detail.artifact_id
                )),
            }),
            other => Ok(ExecSummary {
                outcome: "failed".to_owned(),
                attempts,
                witness,
                reached_states,
                result: None,
                error: Some(format!("non-terminal durable boundary: {other:?}")),
            }),
        },
        Ok(other) => Ok(ExecSummary {
            outcome: "failed".to_owned(),
            attempts,
            witness,
            reached_states,
            result: None,
            error: Some(format!("unexpected durable response: {other:?}")),
        }),
        Err(err) => Ok(ExecSummary {
            outcome: "failed".to_owned(),
            attempts,
            witness,
            reached_states,
            result: None,
            error: Some(err.to_string()),
        }),
    }
}

fn inspect_machine(
    machine: &Machine,
    run_id: &str,
) -> (u32, Option<CulminationWitness>, Vec<String>) {
    let Some(run) = machine.projection().runs.get(run_id) else {
        return (0, None, Vec::new());
    };
    let mut max_attempt = 0_u32;
    let mut witness: Option<CulminationWitness> = None;
    let mut reached = BTreeSet::new();

    for scope in run.scopes.values() {
        if scope.scope_attempt > max_attempt {
            max_attempt = scope.scope_attempt;
        }
        if let Some(witness_ref) = &scope.witness
            && let Some(record) = machine.artifact(witness_ref)
            && let Ok(decoded) = CulminationWitness::decode_and_verify(&record.bytes)
        {
            if let CriterionVerdict::Satisfied { evidence } = &decoded.verdict_value
                && let Some(arr) = evidence.get("reached_states").and_then(Value::as_array)
            {
                for item in arr.iter().filter_map(Value::as_str) {
                    reached.insert(item.to_owned());
                }
            }
            witness = Some(decoded);
        }
    }

    (max_attempt, witness, reached.into_iter().collect())
}

/// Deterministic in-memory logical Clock authority used by `telic apply --store ...`.
struct DeterministicClock {
    source_id: String,
    source_generation: String,
    observations: BTreeMap<String, ClockObservation>,
    heads: BTreeMap<String, String>,
}

const MANIFEST_CLOCK_DOMAIN: &str = "telic.manifest.deterministic-clock/1";

impl DeterministicClock {
    fn new() -> Self {
        let source_generation = format!(
            "sha256:{}",
            telic_core::sha256_bytes(MANIFEST_CLOCK_DOMAIN.as_bytes())
        );
        Self {
            source_id: "clock:telic-manifest".to_owned(),
            source_generation,
            observations: BTreeMap::new(),
            heads: BTreeMap::new(),
        }
    }

    fn issue_for_run(
        &mut self,
        run_id: &str,
        logical_time: u64,
    ) -> ManifestResult<ClockObservationRef> {
        let scope = execution_clock_scope(run_id)
            .map_err(|err| ManifestError::Validation(err.to_string()))?;
        let observed_unix_ms = logical_time.saturating_mul(1_000);
        let observation_id = clock_observation_id(
            &self.source_id,
            &self.source_generation,
            &scope,
            logical_time,
            observed_unix_ms,
        )
        .map_err(|err| ManifestError::Validation(err.to_string()))?;
        let obs = ClockObservation {
            clock_version: CLOCK_OBSERVATION_VERSION.to_owned(),
            observation_id: observation_id.clone(),
            source_id: self.source_id.clone(),
            source_generation: self.source_generation.clone(),
            scope: scope.clone(),
            logical_time,
            observed_unix_ms,
        };
        let reference = obs.reference();
        self.observations.insert(observation_id.clone(), obs);
        self.heads.insert(scope, observation_id);
        Ok(reference)
    }
}

impl ClockObservationAuthority for DeterministicClock {
    fn resolve(&mut self, reference: &ClockObservationRef) -> DurableResult<ClockObservation> {
        self.observations
            .get(&reference.observation_id)
            .cloned()
            .ok_or_else(|| {
                DurableError::Validation(format!(
                    "unknown clock observation {}",
                    reference.observation_id
                ))
            })
    }
}

impl ExecutionClockAuthority for DeterministicClock {
    fn with_current_head(
        &mut self,
        reference: &ClockObservationRef,
        commit: &mut dyn FnMut(&ClockObservation) -> DurableResult<()>,
    ) -> DurableResult<()> {
        let head = self.heads.get(&reference.scope).ok_or_else(|| {
            DurableError::Validation(format!("unknown clock scope {}", reference.scope))
        })?;
        if head != &reference.observation_id {
            return Err(DurableError::Validation(
                "clock observation is no longer the current head".to_owned(),
            ));
        }
        let obs = self.resolve(reference)?;
        commit(&obs)
    }
}
