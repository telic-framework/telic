//! Reference Oracle verification runner and plugin for Telic.
//!
//! Inspired by specification-driven oracle verification, this crate provides:
//! - formal [`OracleLaw`] declarations,
//! - deterministic seeded history generation ([`SplitMix64`]),
//! - fingerprint-preserving delta shrinking ([`shrink_preserving_fingerprint`]),
//! - `min_reach` state-coverage enforcement and `calibration_mutants` survival checks,
//! - built-in drivers for state machines, patch safety, and kernel refinement, and
//! - an in-process and stdio [`OraclePlugin`] implementing `telic_runtime::PluginHost`.

#![forbid(unsafe_code)]

mod command_calibration;
mod command_gate;
mod drivers;
mod engine;
mod model;
mod plugin;

pub use command_calibration::{
    CommandCalibrationConfig, CommandCalibrationFile, CommandCalibrationReport, CommandMutantSpec,
    DEFAULT_CALIBRATION_MIN_TIMEOUT_MS, DEFAULT_CALIBRATION_TIMEOUT_MULTIPLIER, MutantReplace,
    MutantWriteFile, load_command_calibration_file, parse_strict_calibration_yaml,
    run_command_calibration,
};
pub use command_gate::{
    CommandGateSpec, DEFAULT_COMMAND_GATE_CHECK_ID, DEFAULT_COMMAND_GATE_TIMEOUT_MS,
    MAX_COMMAND_OUTPUT_BYTES, extract_candidate_payload, run_command_gate,
};

pub use drivers::{KernelRefinementDriver, PatchSafetyDriver, StateMachineDriver, builtin_driver};
pub use engine::{
    check_calibration_mutants, run_oracle_verification, shrink_preserving_fingerprint,
};
pub use model::{
    CalibrationReport, HistoryEvaluation, LawViolation, ORACLE_REPORT_VERSION, OracleConfig,
    OracleDriver, OracleLaw, OracleRunResult, OracleStep, SplitMix64,
};
pub use plugin::{
    ORACLE_IMPLEMENTATION_ID, ORACLE_IMPLEMENTATION_REVISION, OraclePlugin,
    serve_plugin_host_stdio, serve_stdio,
};

#[cfg(test)]
mod tests {
    use serde_json::json;
    use telic_core::{CriterionVerdict, VerdictFingerprint};
    use telic_runtime::{PluginHost, PluginRequest, PluginResponse};

    use crate::{
        KernelRefinementDriver, OracleConfig, OracleDriver, OraclePlugin, OracleStep,
        PatchSafetyDriver, StateMachineDriver, check_calibration_mutants, run_oracle_verification,
        shrink_preserving_fingerprint,
    };

    #[test]
    fn state_machine_driver_satisfies_valid_candidate_and_tracks_min_reach() {
        let driver = StateMachineDriver;
        let config = OracleConfig {
            seed: 42,
            cases: 32,
            max_steps: 10,
            min_reach: vec![
                "state.init".to_owned(),
                "state.pending_positive".to_owned(),
                "state.withdraw_rejected".to_owned(),
                "state.committed".to_owned(),
                "state.reset".to_owned(),
            ],
            calibration_mutants: Vec::new(),
        };
        let result = run_oracle_verification(&driver, &driver.reference_candidate(), &config);
        match result.verdict {
            CriterionVerdict::Satisfied { evidence } => {
                assert_eq!(evidence["cases_run"], json!(32));
                assert_eq!(evidence["seed"], json!(42));
                assert_eq!(result.law_ids.len(), 3);
            }
            other => panic!("expected satisfied verdict, got {other:?}"),
        }
    }

    #[test]
    fn shrinking_preserves_exact_fingerprint_and_minimizes_history() {
        let driver = StateMachineDriver;
        let buggy_candidate = json!({
            "allow_underflow": true,
            "stale_commit_seq": false,
            "leak_pending_on_reset": false
        });
        let long_history = vec![
            OracleStep {
                kind: "deposit".to_owned(),
                args: json!({ "amount": 2 }),
            },
            OracleStep {
                kind: "reset".to_owned(),
                args: json!({}),
            },
            OracleStep {
                kind: "commit".to_owned(),
                args: json!({}),
            },
            OracleStep {
                kind: "withdraw".to_owned(),
                args: json!({ "amount": 5 }),
            },
            OracleStep {
                kind: "deposit".to_owned(),
                args: json!({ "amount": 10 }),
            },
        ];
        let target_fp = VerdictFingerprint {
            law: "law.non_negative_balance".to_owned(),
            checkpoint: "after_withdraw".to_owned(),
            code: "balance_underflow".to_owned(),
        };
        let shrunk = shrink_preserving_fingerprint(
            &driver,
            &buggy_candidate,
            &long_history,
            &target_fp,
            None,
        );
        assert_eq!(shrunk.len(), 1);
        assert_eq!(shrunk[0].kind, "withdraw");

        let re_eval = driver.run_history(&buggy_candidate, &shrunk, None);
        assert_eq!(
            re_eval.violation.expect("must still violate").fingerprint,
            target_fp
        );
    }

    #[test]
    fn min_reach_failure_returns_inconclusive() {
        let driver = StateMachineDriver;
        let config = OracleConfig {
            seed: 7,
            cases: 8,
            max_steps: 4,
            min_reach: vec!["state.unreachable_tag".to_owned()],
            calibration_mutants: Vec::new(),
        };
        let result = run_oracle_verification(&driver, &driver.reference_candidate(), &config);
        match result.verdict {
            CriterionVerdict::Inconclusive { code, .. } => {
                assert_eq!(code, "min_reach_not_satisfied");
            }
            other => panic!("expected inconclusive verdict, got {other:?}"),
        }
    }

    #[test]
    fn calibration_mutants_kill_all_declared_mutants_and_flag_survivors() {
        let driver = StateMachineDriver;
        let config = OracleConfig {
            seed: 99,
            cases: 40,
            max_steps: 12,
            min_reach: Vec::new(),
            calibration_mutants: vec![
                "mutant.skip_underflow_guard".to_owned(),
                "mutant.stale_commit_seq".to_owned(),
                "mutant.leak_pending_on_reset".to_owned(),
            ],
        };
        let report = check_calibration_mutants(&driver, &driver.reference_candidate(), &config);
        assert!(report.passed(), "expected 0 surviving mutants: {report:?}");
        assert_eq!(report.killed.len(), 3);

        let mut with_noop = config;
        with_noop
            .calibration_mutants
            .push("mutant.noop_unobserved".to_owned());
        let bad_report =
            check_calibration_mutants(&driver, &driver.reference_candidate(), &with_noop);
        assert!(!bad_report.passed());
        assert_eq!(bad_report.survived, vec!["mutant.noop_unobserved"]);
    }

    #[test]
    fn patch_safety_and_kernel_refinement_drivers_kill_their_mutants() {
        let patch_driver = PatchSafetyDriver;
        let patch_cfg = OracleConfig {
            seed: 123,
            cases: 32,
            max_steps: 10,
            min_reach: Vec::new(),
            calibration_mutants: vec![
                "mutant.bypass_bounds_check".to_owned(),
                "mutant.nondeterministic_tiebreak".to_owned(),
                "mutant.allow_path_escape".to_owned(),
            ],
        };
        let patch_cal = check_calibration_mutants(
            &patch_driver,
            &patch_driver.reference_candidate(),
            &patch_cfg,
        );
        assert!(
            patch_cal.passed(),
            "patch calibration failed: {patch_cal:?}"
        );

        let kernel_driver = KernelRefinementDriver;
        let kernel_cfg = OracleConfig {
            seed: 321,
            cases: 32,
            max_steps: 10,
            min_reach: Vec::new(),
            calibration_mutants: vec![
                "mutant.drop_witness_check".to_owned(),
                "mutant.mutate_frozen_domain".to_owned(),
                "mutant.non_deterministic_order".to_owned(),
            ],
        };
        let kernel_cal = check_calibration_mutants(
            &kernel_driver,
            &kernel_driver.reference_candidate(),
            &kernel_cfg,
        );
        assert!(
            kernel_cal.passed(),
            "kernel calibration failed: {kernel_cal:?}"
        );
    }

    #[test]
    fn oracle_plugin_host_serves_describe_and_verify() {
        let mut plugin = OraclePlugin::new();
        let manifest = plugin.describe().expect("describe succeeds");
        assert!(manifest.components.contains_key("oracle.verify"));
        assert!(manifest.components.contains_key("oracle.verify_patch"));
        assert!(manifest.components.contains_key("oracle.verify_kernel"));

        let response = plugin
            .invoke(PluginRequest::Call {
                component: "oracle.verify_patch".to_owned(),
                input: json!({
                    "candidate": {
                        "target_path": "src/parser.rs",
                        "bounds_checked": false,
                        "deterministic_sort": true
                    },
                    "config": { "seed": 11, "cases": 16, "max_steps": 8 }
                }),
            })
            .expect("invoke succeeds");
        let PluginResponse::CallResult { value } = response else {
            panic!("expected output response");
        };
        let verdict: CriterionVerdict = serde_json::from_value(value).expect("valid verdict");
        match verdict {
            CriterionVerdict::Violated { fingerprint, .. } => {
                assert_eq!(fingerprint.law, "law.bounds_checked_parser");
                assert_eq!(fingerprint.code, "out_of_bounds_panic");
            }
            other => panic!("expected violated verdict, got {other:?}"),
        }
    }
}
