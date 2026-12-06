//! Seeded history execution, fingerprint-preserving delta shrinking, and calibration checks.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use telic_core::{CriterionVerdict, VerdictFingerprint};

use crate::model::{
    CalibrationReport, ORACLE_REPORT_VERSION, OracleConfig, OracleDriver, OracleRunResult,
    OracleStep, SplitMix64,
};

/// Execute deterministic seeded Oracle verification against `candidate`.
pub fn run_oracle_verification(
    driver: &dyn OracleDriver,
    candidate: &Value,
    config: &OracleConfig,
) -> OracleRunResult {
    run_oracle_with_mutant(driver, candidate, config, None)
}

/// Run calibration mutant survival checks against the driver's reference candidate.
///
/// Every mutant declared in `config.calibration_mutants` must be killed by at
/// least one Law; any surviving mutant is reported in `CalibrationReport::survived`.
pub fn check_calibration_mutants(
    driver: &dyn OracleDriver,
    reference_candidate: &Value,
    config: &OracleConfig,
) -> CalibrationReport {
    let mut killed = Vec::new();
    let mut survived = Vec::new();
    let mut eval_config = config.clone();
    // Calibration checks whether each mutant violates at least one law; min_reach is checked
    // on the main verification run.
    eval_config.min_reach.clear();

    for mutant in &config.calibration_mutants {
        let result =
            run_oracle_with_mutant(driver, reference_candidate, &eval_config, Some(mutant));
        match result.verdict {
            CriterionVerdict::Violated { .. } => killed.push(mutant.clone()),
            CriterionVerdict::Satisfied { .. } | CriterionVerdict::Inconclusive { .. } => {
                survived.push(mutant.clone());
            }
        }
    }

    CalibrationReport { killed, survived }
}

#[allow(clippy::too_many_lines)]
fn run_oracle_with_mutant(
    driver: &dyn OracleDriver,
    candidate: &Value,
    config: &OracleConfig,
    mutant: Option<&str>,
) -> OracleRunResult {
    let law_ids: Vec<String> = driver.laws().into_iter().map(|law| law.id).collect();
    let mut rng = SplitMix64::new(config.seed);
    let mut reached_states = BTreeSet::new();
    let mut cases_run = 0_u32;

    if config.cases == 0 || config.max_steps == 0 {
        return OracleRunResult {
            report_version: ORACLE_REPORT_VERSION.to_owned(),
            driver_id: driver.driver_id().to_owned(),
            seed: config.seed,
            cases_run: 0,
            reached_states,
            law_ids,
            verdict: CriterionVerdict::Inconclusive {
                code: "invalid_oracle_config".to_owned(),
                reason: "oracle cases and max_steps must both be positive".to_owned(),
            },
        };
    }

    for case_index in 0..config.cases {
        cases_run += 1;
        let len = u32::try_from(rng.next_bounded(config.max_steps as usize))
            .unwrap_or(0)
            .saturating_add(1);
        let mut history = Vec::with_capacity(len as usize);
        for step_index in 0..len {
            let step = driver.generate_step(&mut rng, step_index, &history);
            history.push(step);
        }

        let evaluation = driver.run_history(candidate, &history, mutant);
        reached_states.extend(evaluation.reached_states);

        if let Some((code, reason)) = evaluation.inconclusive {
            return OracleRunResult {
                report_version: ORACLE_REPORT_VERSION.to_owned(),
                driver_id: driver.driver_id().to_owned(),
                seed: config.seed,
                cases_run,
                reached_states,
                law_ids,
                verdict: CriterionVerdict::Inconclusive { code, reason },
            };
        }

        if let Some(violation) = evaluation.violation {
            let shrunk = shrink_preserving_fingerprint(
                driver,
                candidate,
                &history,
                &violation.fingerprint,
                mutant,
            );
            let counterexample = json!({
                "driver_id": driver.driver_id(),
                "seed": config.seed,
                "case_index": case_index,
                "original_steps": history.len(),
                "shrunk_steps": shrunk.len(),
                "history": shrunk,
            });
            return OracleRunResult {
                report_version: ORACLE_REPORT_VERSION.to_owned(),
                driver_id: driver.driver_id().to_owned(),
                seed: config.seed,
                cases_run,
                reached_states,
                law_ids,
                verdict: CriterionVerdict::Violated {
                    fingerprint: violation.fingerprint,
                    counterexample,
                    diagnostics: Some(violation.diagnostics),
                },
            };
        }
    }

    let missing_states: Vec<String> = config
        .min_reach
        .iter()
        .filter(|required| !reached_states.contains(required.as_str()))
        .cloned()
        .collect();
    if !missing_states.is_empty() {
        return OracleRunResult {
            report_version: ORACLE_REPORT_VERSION.to_owned(),
            driver_id: driver.driver_id().to_owned(),
            seed: config.seed,
            cases_run,
            reached_states,
            law_ids,
            verdict: CriterionVerdict::Inconclusive {
                code: "min_reach_not_satisfied".to_owned(),
                reason: format!(
                    "oracle did not reach required state tags: {}",
                    missing_states.join(", ")
                ),
            },
        };
    }

    let reached_list: Vec<String> = reached_states.iter().cloned().collect();
    let evidence = json!({
        "driver_id": driver.driver_id(),
        "seed": config.seed,
        "cases_run": cases_run,
        "reached_states": reached_list,
        "law_ids": law_ids,
    });
    OracleRunResult {
        report_version: ORACLE_REPORT_VERSION.to_owned(),
        driver_id: driver.driver_id().to_owned(),
        seed: config.seed,
        cases_run,
        reached_states,
        law_ids,
        verdict: CriterionVerdict::Satisfied { evidence },
    }
}

/// Deterministically minimize `failing_history` while preserving the exact
/// `(law, checkpoint, code)` [`VerdictFingerprint`].
pub fn shrink_preserving_fingerprint(
    driver: &dyn OracleDriver,
    candidate: &Value,
    failing_history: &[OracleStep],
    target_fingerprint: &VerdictFingerprint,
    mutant: Option<&str>,
) -> Vec<OracleStep> {
    let mut current = failing_history.to_vec();
    if current.len() <= 1 {
        return current;
    }

    let reproduces = |steps: &[OracleStep]| -> bool {
        if steps.is_empty() {
            return false;
        }
        let eval = driver.run_history(candidate, steps, mutant);
        eval.violation
            .as_ref()
            .is_some_and(|v| &v.fingerprint == target_fingerprint)
    };

    // Phase 1: Binary/prefix truncation to drop trailing irrelevant steps quickly.
    let mut low = 1_usize;
    let mut high = current.len();
    while low < high {
        let mid = low + (high - low) / 2;
        if reproduces(&current[..mid]) {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    current.truncate(high);

    // Phase 2: Delta-debugging (ddmin) chunk removal while preserving exact fingerprint.
    let mut granularity = 2_usize;
    while current.len() > 1 {
        let len = current.len();
        let chunk_size = len.div_ceil(granularity);
        let mut reduced = false;

        let mut start = 0_usize;
        while start < len {
            let end = (start + chunk_size).min(len);
            let mut trial = Vec::with_capacity(len - (end - start));
            trial.extend_from_slice(&current[..start]);
            trial.extend_from_slice(&current[end..]);
            if reproduces(&trial) {
                current = trial;
                granularity = granularity.saturating_sub(1).max(2);
                reduced = true;
                break;
            }
            start = end;
        }

        if !reduced {
            if granularity >= len {
                break;
            }
            granularity = (granularity * 2).min(len);
        }
    }

    current
}
