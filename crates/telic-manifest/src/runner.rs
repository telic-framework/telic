//! Manifest apply runner: calibration mutant survival gate, embedded & durable execution,
//! `min_reach` coverage check, and structured `ApplyReport` generation.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{Value, json};
use telic_core::{
    ArtifactRef, CriterionVerdict, CulminationWitness, Machine, RunExecutionStatus, RunFailure,
};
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
    PluginRequest, PluginResponse, decode_strict_json_value,
};
use telic_store_sqlite::SqliteStore;

use crate::error::{ManifestError, ManifestResult};
use crate::model::{
    APPLY_REPORT_VERSION, ApplyOptions, ApplyReport, CalibrationMutantSpec, CompiledManifest,
    SubprocessProviderSpec,
};
use crate::providers::{DispatchLedger, build_builtin_router};
use crate::subprocess::SubprocessPluginHost;

/// Default `SQLite` domain name used by `telic apply`, `telic resume`, and `telic backlog`.
pub const MANIFEST_STORE_DOMAIN: &str = "manifest-apply";
/// Stable logical clock source ID used by `telic apply`, `telic resume`, and `telic backlog`.
pub const MANIFEST_CLOCK_SOURCE_ID: &str = "clock:telic-manifest";
/// Frozen logical clock generation seed for manifest durable execution.
pub const MANIFEST_CLOCK_DOMAIN: &str = "telic.manifest.deterministic-clock/1";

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
    let gate = run_calibration_gate(compiled)?;
    if !gate.passed {
        return Ok(ApplyReport {
            report_version: APPLY_REPORT_VERSION.to_owned(),
            plan_id: compiled.plan_id.clone(),
            run_id,
            outcome: "calibration_failed".to_owned(),
            calibration_mutants_killed: gate.killed,
            calibration_mutants_survived: gate.survived,
            reached_states: Vec::new(),
            attempts: 0,
            witness: None,
            result: None,
            error: gate.error,
            diagnostic_artifact: None,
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

    Ok(finalize_apply_report(
        compiled,
        run_id,
        gate.killed,
        gate.survived,
        exec,
    ))
}

/// Execute a [`CompiledManifest`] against an explicit durable [`DurableStore`] and
/// [`ExecutionClockAuthority`] (such as a co-located `SqliteClock`), running calibration
/// pre-checks and `min_reach` enforcement.
///
/// # Errors
///
/// Returns an error on infrastructure or configuration failures.
#[allow(clippy::too_many_arguments)]
pub fn apply_manifest_with_store_and_clock<
    S: DurableStore,
    C: ExecutionClockAuthority + 'static,
>(
    compiled: &CompiledManifest,
    options: &ApplyOptions,
    ledger: &DispatchLedger,
    store: S,
    clock: C,
    clock_ref: ClockObservationRef,
    owner: &str,
    lease_ttl: u64,
) -> ManifestResult<ApplyReport> {
    let run_id = options
        .run_id
        .clone()
        .unwrap_or_else(|| format!("run:manifest:{}", compiled.sealed_plan.candidate.name));

    let gate = run_calibration_gate(compiled)?;
    if !gate.passed {
        return Ok(ApplyReport {
            report_version: APPLY_REPORT_VERSION.to_owned(),
            plan_id: compiled.plan_id.clone(),
            run_id,
            outcome: "calibration_failed".to_owned(),
            calibration_mutants_killed: gate.killed,
            calibration_mutants_survived: gate.survived,
            reached_states: Vec::new(),
            attempts: 0,
            witness: None,
            result: None,
            error: gate.error,
            diagnostic_artifact: None,
        });
    }

    let input = if options.input.is_null() {
        json!({})
    } else {
        options.input.clone()
    };

    let exec = execute_durable_with_store_and_clock(
        compiled, &run_id, &input, store, clock, clock_ref, owner, lease_ttl, ledger,
    )?;

    Ok(finalize_apply_report(
        compiled,
        run_id,
        gate.killed,
        gate.survived,
        exec,
    ))
}

fn finalize_apply_report(
    compiled: &CompiledManifest,
    run_id: String,
    killed: Vec<String>,
    survived: Vec<String>,
    exec: ExecSummary,
) -> ApplyReport {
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

    ApplyReport {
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
        diagnostic_artifact: exec.diagnostic_artifact,
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExternalCalibrationReport {
    killed: Vec<String>,
    survived: Vec<String>,
    #[serde(default)]
    timed_out: Vec<String>,
    #[serde(default)]
    unviable: Vec<String>,
    #[serde(default)]
    #[allow(dead_code)]
    baseline_ms: Option<u64>,
}

struct EffectiveCalibrationSuite {
    oracle_driver: Option<String>,
    min_kill_rate: Option<f64>,
    mutants: Vec<String>,
}

struct CalibrationGateOutcome {
    passed: bool,
    killed: Vec<String>,
    survived: Vec<String>,
    error: Option<String>,
}

fn collect_calibration_suites(
    compiled: &CompiledManifest,
) -> ManifestResult<Vec<EffectiveCalibrationSuite>> {
    let mut suites = Vec::new();
    if !compiled.policy.calibration_mutants.is_empty() {
        suites.push(EffectiveCalibrationSuite {
            oracle_driver: compiled.policy.oracle_driver.clone(),
            min_kill_rate: None,
            mutants: compiled.policy.calibration_mutants.clone(),
        });
    }
    for suite in &compiled.policy.calibration_suites {
        let driver = suite.oracle_driver.trim();
        if driver.is_empty() {
            return Err(ManifestError::Validation(
                "policy.calibration_suites entry oracle_driver must be non-empty".to_owned(),
            ));
        }
        if let Some(rate) = suite.min_kill_rate
            && (!rate.is_finite() || !(0.0..=1.0).contains(&rate))
        {
            return Err(ManifestError::Validation(format!(
                "policy.calibration_suites entry for {driver:?} has invalid min_kill_rate {rate:?}; expected finite value in 0.0..=1.0"
            )));
        }
        let mut mutants = Vec::with_capacity(suite.mutants.len());
        for m in &suite.mutants {
            let id = m.id().trim();
            if id.is_empty() {
                return Err(ManifestError::Validation(format!(
                    "policy.calibration_suites entry for {driver:?} contains an empty mutant ID"
                )));
            }
            mutants.push(match m {
                CalibrationMutantSpec::Id(raw) => raw.clone(),
                CalibrationMutantSpec::Detailed { id, .. } => id.clone(),
            });
        }
        suites.push(EffectiveCalibrationSuite {
            oracle_driver: Some(suite.oracle_driver.clone()),
            min_kill_rate: suite.min_kill_rate,
            mutants,
        });
    }
    Ok(suites)
}

fn evaluate_suite_failure(
    driver_label: &str,
    min_kill_rate: Option<f64>,
    killed: &[String],
    survived: &[String],
    timed_out: &[String],
    unviable: &[String],
) -> Option<String> {
    if !unviable.is_empty() {
        return Some(format!(
            "{} unviable mutant(s) for {driver_label}: {}",
            unviable.len(),
            unviable.join(", ")
        ));
    }
    if let Some(min_rate) = min_kill_rate {
        let caught = killed.len() + timed_out.len();
        let total = caught + survived.len();
        #[allow(clippy::cast_precision_loss)]
        let actual_rate = if total == 0 {
            1.0
        } else {
            (caught as f64) / (total as f64)
        };
        if actual_rate < min_rate {
            return Some(format!(
                "driver {driver_label:?} kill rate {actual_rate:.3} below min_kill_rate {min_rate:.3} (survived: {})",
                survived.join(", ")
            ));
        }
        None
    } else if !survived.is_empty() {
        Some(format!(
            "{} surviving mutant(s) for {driver_label}: {}",
            survived.len(),
            survived.join(", ")
        ))
    } else {
        None
    }
}

fn run_calibration_gate(compiled: &CompiledManifest) -> ManifestResult<CalibrationGateOutcome> {
    let suites = collect_calibration_suites(compiled)?;
    if suites.is_empty() {
        return Ok(CalibrationGateOutcome {
            passed: true,
            killed: Vec::new(),
            survived: Vec::new(),
            error: None,
        });
    }

    if let Some(selected) = compiled.binding.components.get("oracle.calibrate")
        && let Some(exec_spec) = compiled.provider_execs.get(&selected.provider_id)
    {
        return run_external_calibration_gate(compiled, &selected.provider_id, exec_spec, &suites);
    }

    let mut all_killed = Vec::new();
    let mut all_survived = Vec::new();
    let mut failure_reasons = Vec::new();

    for suite in &suites {
        let mut seen = BTreeSet::new();
        for mutant in &suite.mutants {
            if !seen.insert(mutant.as_str()) {
                return Err(ManifestError::Validation(format!(
                    "calibration suite contains duplicate mutant ID {mutant:?}"
                )));
            }
        }
        let driver_id = suite
            .oracle_driver
            .as_deref()
            .unwrap_or("oracle.state_machine");
        let driver = builtin_driver(driver_id).ok_or_else(|| {
            ManifestError::Validation(format!(
                "oracle_driver {driver_id:?} is not a recognized built-in oracle driver"
            ))
        })?;
        if suite.mutants.is_empty() {
            continue;
        }
        let config = OracleConfig {
            seed: compiled.policy.seed,
            cases: compiled.policy.cases,
            max_steps: compiled.policy.max_steps,
            min_reach: Vec::new(),
            calibration_mutants: suite.mutants.clone(),
        };
        let report =
            check_calibration_mutants(driver.as_ref(), &driver.reference_candidate(), &config);
        if let Some(reason) = evaluate_suite_failure(
            driver_id,
            suite.min_kill_rate,
            &report.killed,
            &report.survived,
            &[],
            &[],
        ) {
            failure_reasons.push(reason);
        }
        all_killed.extend(report.killed);
        all_survived.extend(report.survived);
    }

    let passed = failure_reasons.is_empty();
    let error = (!passed).then(|| {
        format!(
            "calibration gate failed closed: {}",
            failure_reasons.join("; ")
        )
    });
    Ok(CalibrationGateOutcome {
        passed,
        killed: all_killed,
        survived: all_survived,
        error,
    })
}

#[allow(clippy::too_many_lines)]
fn run_external_calibration_gate(
    compiled: &CompiledManifest,
    provider_id: &str,
    exec_spec: &SubprocessProviderSpec,
    suites: &[EffectiveCalibrationSuite],
) -> ManifestResult<CalibrationGateOutcome> {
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

    let mut all_killed = Vec::new();
    let mut all_survived = Vec::new();
    let mut failure_reasons = Vec::new();

    for suite in suites {
        let mut expected = BTreeSet::new();
        for mutant in &suite.mutants {
            if !expected.insert(mutant.as_str()) {
                return Err(ManifestError::Validation(format!(
                    "policy.calibration_mutants contains duplicate mutant ID {mutant:?}"
                )));
            }
        }
        if suite.mutants.is_empty() {
            continue;
        }

        let mut input_map = serde_json::Map::new();
        input_map.insert("calibration_mutants".to_owned(), json!(suite.mutants));
        input_map.insert("cases".to_owned(), json!(compiled.policy.cases));
        if let Some(driver_id) = &suite.oracle_driver {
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
        let driver_label = suite.oracle_driver.as_deref().unwrap_or(provider_id);
        if let Some(reason) = evaluate_suite_failure(
            driver_label,
            suite.min_kill_rate,
            &report.killed,
            &report.survived,
            &report.timed_out,
            &report.unviable,
        ) {
            failure_reasons.push(reason);
        }
        all_killed.extend(report.killed);
        all_killed.extend(report.timed_out);
        all_survived.extend(report.survived);
        all_survived.extend(report.unviable);
    }

    let passed = failure_reasons.is_empty();
    let error = (!passed).then(|| {
        format!(
            "calibration gate failed closed: {}",
            failure_reasons.join("; ")
        )
    });
    Ok(CalibrationGateOutcome {
        passed,
        killed: all_killed,
        survived: all_survived,
        error,
    })
}

fn validate_calibration_accounting(
    provider_id: &str,
    expected: &BTreeSet<&str>,
    report: &ExternalCalibrationReport,
) -> ManifestResult<()> {
    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    for (bucket_name, entries) in [
        ("killed", &report.killed),
        ("survived", &report.survived),
        ("timed_out", &report.timed_out),
        ("unviable", &report.unviable),
    ] {
        let mut bucket_seen = BTreeSet::new();
        for mutant in entries {
            if !bucket_seen.insert(mutant.as_str()) {
                return Err(ManifestError::Validation(format!(
                    "external oracle.calibrate provider {provider_id:?} reported duplicate {bucket_name} mutant {mutant:?}"
                )));
            }
            if let Some(prev_bucket) = seen.insert(mutant.as_str(), bucket_name) {
                return Err(ManifestError::Validation(format!(
                    "external oracle.calibrate provider {provider_id:?} reported mutant {mutant:?} in both {prev_bucket} and {bucket_name}"
                )));
            }
        }
    }

    let reported: BTreeSet<&str> = seen.keys().copied().collect();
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
    diagnostic_artifact: Option<Value>,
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

    let inspected = inspect_machine(runtime.machine(), run_id);

    match outcome {
        Ok(ExecutionOutcome::Completed { result }) => Ok(ExecSummary {
            outcome: "completed".to_owned(),
            attempts: inspected.attempts,
            witness: inspected.witness,
            reached_states: inspected.reached_states,
            result: Some(result.value),
            error: None,
            diagnostic_artifact: None,
        }),
        Ok(ExecutionOutcome::CulminationInconclusive {
            verdict,
            code,
            reason,
            ..
        }) => {
            let diagnostic_artifact = decode_machine_artifact(runtime.machine(), &verdict);
            Ok(ExecSummary {
                outcome: "inconclusive".to_owned(),
                attempts: inspected.attempts,
                witness: inspected.witness,
                reached_states: inspected.reached_states,
                result: None,
                error: Some(format!("{code}: {reason}")),
                diagnostic_artifact,
            })
        }
        Ok(other) => Ok(ExecSummary {
            outcome: "failed".to_owned(),
            attempts: inspected.attempts,
            witness: inspected.witness,
            reached_states: inspected.reached_states,
            result: None,
            error: Some(format!("non-terminal embedded boundary: {other:?}")),
            diagnostic_artifact: None,
        }),
        Err(err) => {
            let base_msg = err.to_string();
            let (error, diagnostic_artifact) = if let Some((failure, diag)) = inspected.failure {
                let formatted = format_failure_error(&failure, diag.as_ref(), Some(&base_msg));
                (Some(formatted), diag)
            } else {
                (Some(base_msg), None)
            };
            Ok(ExecSummary {
                outcome: "failed".to_owned(),
                attempts: inspected.attempts,
                witness: inspected.witness,
                reached_states: inspected.reached_states,
                result: None,
                error,
                diagnostic_artifact,
            })
        }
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
        if let Some(parent) = std::path::Path::new(path).parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let store = SqliteStore::open(path, MANIFEST_STORE_DOMAIN)?;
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
    let mut clock = DeterministicClock::new();
    let clock_ref = clock.issue_for_run(run_id, 1)?;
    execute_durable_with_store_and_clock(
        compiled,
        run_id,
        input,
        store,
        clock,
        clock_ref,
        "driver:telic-manifest",
        60,
        ledger,
    )
}

#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
fn execute_durable_with_store_and_clock<S: DurableStore, C: ExecutionClockAuthority + 'static>(
    compiled: &CompiledManifest,
    run_id: &str,
    input: &Value,
    store: S,
    clock: C,
    clock_ref: ClockObservationRef,
    owner: &str,
    lease_ttl: u64,
    ledger: &DispatchLedger,
) -> ManifestResult<ExecSummary> {
    let router = build_builtin_router(compiled, ledger)?;
    let admission = ExecutionBindingAdmission::admit(router, compiled.binding.clone())?;
    let mut control = DurableRuntimeControl::open(store, admission, clock)?;

    let command = DurableCommand::StartRun {
        control_version: DURABLE_CONTROL_VERSION.to_owned(),
        run_id: run_id.to_owned(),
        candidate: compiled.sealed_plan.candidate.clone(),
        input: input.clone(),
        execution: ExecutionClaimRequest {
            owner: owner.to_owned(),
            clock: clock_ref,
            ttl: lease_ttl,
        },
    };

    let response = control.submit(command);
    let (mut store, _plugin) = control.into_parts();
    let restored_machine = match store.load_full_audit()? {
        Some(stored) => Machine::restore(stored.state.machine).ok(),
        None => None,
    };
    let inspected = restored_machine
        .as_ref()
        .map_or_else(InspectedMachine::default, |machine| {
            inspect_machine(machine, run_id)
        });

    match response {
        Ok(DurableResponse::RunBoundary { boundary }) => match boundary {
            DurableBoundary::Completed { result } => Ok(ExecSummary {
                outcome: "completed".to_owned(),
                attempts: inspected.attempts,
                witness: inspected.witness,
                reached_states: inspected.reached_states,
                result: Some(result.value),
                error: None,
                diagnostic_artifact: None,
            }),
            DurableBoundary::CulminationInconclusive {
                verdict,
                code,
                reason,
                ..
            } => {
                let diagnostic_artifact = restored_machine
                    .as_ref()
                    .and_then(|machine| decode_machine_artifact(machine, &verdict));
                Ok(ExecSummary {
                    outcome: "inconclusive".to_owned(),
                    attempts: inspected.attempts,
                    witness: inspected.witness,
                    reached_states: inspected.reached_states,
                    result: None,
                    error: Some(format!("{code}: {reason}")),
                    diagnostic_artifact,
                })
            }
            DurableBoundary::Failed { failure } => {
                let diagnostic_artifact = restored_machine
                    .as_ref()
                    .and_then(|machine| decode_machine_artifact(machine, &failure.detail))
                    .or_else(|| inspected.failure.and_then(|(_, diag)| diag));
                let error = Some(format_failure_error(
                    &failure,
                    diagnostic_artifact.as_ref(),
                    None,
                ));
                Ok(ExecSummary {
                    outcome: "failed".to_owned(),
                    attempts: inspected.attempts,
                    witness: inspected.witness,
                    reached_states: inspected.reached_states,
                    result: None,
                    error,
                    diagnostic_artifact,
                })
            }
            other => Ok(ExecSummary {
                outcome: "failed".to_owned(),
                attempts: inspected.attempts,
                witness: inspected.witness,
                reached_states: inspected.reached_states,
                result: None,
                error: Some(format!("non-terminal durable boundary: {other:?}")),
                diagnostic_artifact: None,
            }),
        },
        Ok(other) => Ok(ExecSummary {
            outcome: "failed".to_owned(),
            attempts: inspected.attempts,
            witness: inspected.witness,
            reached_states: inspected.reached_states,
            result: None,
            error: Some(format!("unexpected durable response: {other:?}")),
            diagnostic_artifact: None,
        }),
        Err(err) => {
            let base_msg = err.to_string();
            let (error, diagnostic_artifact) = if let Some((failure, diag)) = inspected.failure {
                let formatted = format_failure_error(&failure, diag.as_ref(), Some(&base_msg));
                (Some(formatted), diag)
            } else {
                (Some(base_msg), None)
            };
            Ok(ExecSummary {
                outcome: "failed".to_owned(),
                attempts: inspected.attempts,
                witness: inspected.witness,
                reached_states: inspected.reached_states,
                result: None,
                error,
                diagnostic_artifact,
            })
        }
    }
}

#[derive(Default)]
struct InspectedMachine {
    attempts: u32,
    witness: Option<CulminationWitness>,
    reached_states: Vec<String>,
    failure: Option<(RunFailure, Option<Value>)>,
}

fn decode_machine_artifact(machine: &Machine, reference: &ArtifactRef) -> Option<Value> {
    let record = machine.artifact(reference)?;
    decode_strict_json_value(&record.bytes).ok()
}

fn format_failure_error(
    failure: &RunFailure,
    diagnostic: Option<&Value>,
    context_msg: Option<&str>,
) -> String {
    if let Some(diag) = diagnostic {
        if let Ok(CriterionVerdict::Violated {
            fingerprint,
            counterexample,
            diagnostics,
        }) = serde_json::from_value::<CriterionVerdict>(diag.clone())
        {
            let header = context_msg.map_or_else(
                || format!("{:?} ({})", failure.class, failure.code),
                str::to_owned,
            );
            let fp = format!(
                "[law={}, checkpoint={}, code={}]",
                fingerprint.law, fingerprint.checkpoint, fingerprint.code
            );
            let note = diagnostics
                .filter(|s| !s.is_empty())
                .map_or_else(String::new, |s| format!(" {s}"));
            let ce = serde_json::to_string(&counterexample).unwrap_or_default();
            return format!(
                "{header}: {fp}{note}; counterexample={ce} (artifact {})",
                failure.detail.artifact_id
            );
        }
        if let Some(obj) = diag.as_object()
            && let Some(code) = obj.get("code").and_then(Value::as_str)
            && let Some(message) = obj.get("message").and_then(Value::as_str)
        {
            return format!(
                "{:?} ({code}): {message} (artifact {})",
                failure.class, failure.detail.artifact_id
            );
        }
        let raw = serde_json::to_string(diag).unwrap_or_default();
        return format!(
            "{:?} ({}): {raw} (artifact {})",
            failure.class, failure.code, failure.detail.artifact_id
        );
    }
    context_msg.map_or_else(
        || {
            format!(
                "{:?} ({}): {}",
                failure.class, failure.code, failure.detail.artifact_id
            )
        },
        str::to_owned,
    )
}

fn inspect_machine(machine: &Machine, run_id: &str) -> InspectedMachine {
    let Some(run) = machine.projection().runs.get(run_id) else {
        return InspectedMachine::default();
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

    let failure = match &run.execution_status {
        RunExecutionStatus::Failed { failure } => {
            let decoded = decode_machine_artifact(machine, &failure.detail);
            Some((failure.clone(), decoded))
        }
        _ => None,
    };

    InspectedMachine {
        attempts: max_attempt,
        witness,
        reached_states: reached.into_iter().collect(),
        failure,
    }
}

/// Deterministic in-memory logical Clock authority used by `telic apply --store ...`.
struct DeterministicClock {
    source_id: String,
    source_generation: String,
    observations: BTreeMap<String, ClockObservation>,
    heads: BTreeMap<String, String>,
}

impl DeterministicClock {
    fn new() -> Self {
        let source_generation = format!(
            "sha256:{}",
            telic_core::sha256_bytes(MANIFEST_CLOCK_DOMAIN.as_bytes())
        );
        Self {
            source_id: MANIFEST_CLOCK_SOURCE_ID.to_owned(),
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
