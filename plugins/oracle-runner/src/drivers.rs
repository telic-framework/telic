//! Built-in reference Oracle drivers for state machines, patch safety, and kernel refinement.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use telic_core::VerdictFingerprint;

use crate::model::{
    HistoryEvaluation, LawViolation, OracleDriver, OracleLaw, OracleStep, SplitMix64,
};

/// Authority domain for the reference state-machine Oracle driver.
pub const STATE_MACHINE_AUTHORITY: &str = "telic.oracle.state-machine/1";
/// Authority domain for the reference patch-safety Oracle driver.
pub const PATCH_SAFETY_AUTHORITY: &str = "telic.oracle.patch-safety/1";
/// Authority domain for the reference kernel-refinement Oracle driver.
pub const KERNEL_REFINEMENT_AUTHORITY: &str = "telic.kernel.refinement/1";

/// Look up a built-in Oracle driver by its stable driver ID.
pub fn builtin_driver(driver_id: &str) -> Option<Box<dyn OracleDriver>> {
    match driver_id {
        "oracle.state_machine" => Some(Box::new(StateMachineDriver)),
        "oracle.patch_safety" => Some(Box::new(PatchSafetyDriver)),
        "oracle.kernel_refinement" => Some(Box::new(KernelRefinementDriver)),
        _ => None,
    }
}

/// Reference bounded ledger state-machine Oracle driver.
#[derive(Debug, Default, Clone, Copy)]
pub struct StateMachineDriver;

impl OracleDriver for StateMachineDriver {
    fn driver_id(&self) -> &'static str {
        "oracle.state_machine"
    }

    fn laws(&self) -> Vec<OracleLaw> {
        vec![
            OracleLaw {
                id: "law.non_negative_balance".to_owned(),
                statement: "Committed and pending balances must never become negative.".to_owned(),
                authority: STATE_MACHINE_AUTHORITY.to_owned(),
                limits: "Applies to all deposit, withdraw, commit, and reset transitions."
                    .to_owned(),
            },
            OracleLaw {
                id: "law.monotonic_commit_seq".to_owned(),
                statement: "Every commit step must strictly increment commit_seq by 1.".to_owned(),
                authority: STATE_MACHINE_AUTHORITY.to_owned(),
                limits: "Assumes commit_seq fits within exact 53-bit integers.".to_owned(),
            },
            OracleLaw {
                id: "law.reset_clears_pending".to_owned(),
                statement:
                    "Reset must clear pending delta to zero without altering committed balance."
                        .to_owned(),
                authority: STATE_MACHINE_AUTHORITY.to_owned(),
                limits: "Applies after any non-zero deposit or withdraw.".to_owned(),
            },
        ]
    }

    fn generate_step(
        &self,
        rng: &mut SplitMix64,
        _step_index: u32,
        _history: &[OracleStep],
    ) -> OracleStep {
        let amount = i64::try_from(rng.next_bounded(5)).unwrap_or(0) + 1;
        match rng.next_bounded(4) {
            0 => OracleStep {
                kind: "deposit".to_owned(),
                args: json!({ "amount": amount }),
            },
            1 => OracleStep {
                kind: "withdraw".to_owned(),
                args: json!({ "amount": amount }),
            },
            2 => OracleStep {
                kind: "commit".to_owned(),
                args: json!({}),
            },
            _ => OracleStep {
                kind: "reset".to_owned(),
                args: json!({}),
            },
        }
    }

    #[allow(clippy::too_many_lines)]
    fn run_history(
        &self,
        candidate: &Value,
        history: &[OracleStep],
        mutant: Option<&str>,
    ) -> HistoryEvaluation {
        let mut reached = BTreeSet::new();
        reached.insert("state.init".to_owned());

        let allow_underflow = candidate_flag(candidate, "allow_underflow")
            || mutant == Some("mutant.skip_underflow_guard");
        let stale_commit_seq = candidate_flag(candidate, "stale_commit_seq")
            || mutant == Some("mutant.stale_commit_seq");
        let leak_pending_on_reset = candidate_flag(candidate, "leak_pending_on_reset")
            || mutant == Some("mutant.leak_pending_on_reset");

        // Independent reference model state
        let mut model_balance: i64 = 0;
        let mut model_pending: i64 = 0;
        let mut model_commit_seq: u64 = 0;

        // Concrete system-under-test state
        let mut sut_balance: i64 = 0;
        let mut sut_pending: i64 = 0;
        let mut sut_commit_seq: u64 = 0;

        for step in history {
            match step.kind.as_str() {
                "deposit" => {
                    let amount = step.args.get("amount").and_then(Value::as_i64).unwrap_or(1);
                    model_pending += amount;
                    sut_pending += amount;
                    reached.insert("state.pending_positive".to_owned());
                }
                "withdraw" => {
                    let amount = step.args.get("amount").and_then(Value::as_i64).unwrap_or(1);
                    if model_balance + model_pending >= amount {
                        model_pending -= amount;
                        reached.insert("state.withdraw_accepted".to_owned());
                    } else {
                        reached.insert("state.withdraw_rejected".to_owned());
                    }

                    if allow_underflow || sut_balance + sut_pending >= amount {
                        sut_pending -= amount;
                    }
                    if sut_balance + sut_pending < 0 {
                        return HistoryEvaluation {
                            reached_states: reached,
                            violation: Some(LawViolation {
                                fingerprint: VerdictFingerprint {
                                    law: "law.non_negative_balance".to_owned(),
                                    checkpoint: "after_withdraw".to_owned(),
                                    code: "balance_underflow".to_owned(),
                                },
                                diagnostics: format!(
                                    "SUT allowed negative effective balance {} (reference model {})",
                                    sut_balance + sut_pending,
                                    model_balance + model_pending
                                ),
                            }),
                            inconclusive: None,
                        };
                    }
                }
                "commit" => {
                    model_balance += model_pending;
                    model_pending = 0;
                    model_commit_seq += 1;

                    sut_balance += sut_pending;
                    sut_pending = 0;
                    if !stale_commit_seq {
                        sut_commit_seq += 1;
                    }
                    reached.insert("state.committed".to_owned());

                    if sut_commit_seq != model_commit_seq {
                        return HistoryEvaluation {
                            reached_states: reached,
                            violation: Some(LawViolation {
                                fingerprint: VerdictFingerprint {
                                    law: "law.monotonic_commit_seq".to_owned(),
                                    checkpoint: "after_commit".to_owned(),
                                    code: "commit_seq_diverged".to_owned(),
                                },
                                diagnostics: format!(
                                    "SUT commit_seq={sut_commit_seq} diverged from reference model {model_commit_seq}"
                                ),
                            }),
                            inconclusive: None,
                        };
                    }
                }
                "reset" => {
                    let had_pending = model_pending != 0;
                    model_pending = 0;
                    if !leak_pending_on_reset {
                        sut_pending = 0;
                    }
                    reached.insert("state.reset".to_owned());

                    if had_pending && sut_pending != 0 {
                        return HistoryEvaluation {
                            reached_states: reached,
                            violation: Some(LawViolation {
                                fingerprint: VerdictFingerprint {
                                    law: "law.reset_clears_pending".to_owned(),
                                    checkpoint: "after_reset".to_owned(),
                                    code: "pending_delta_leaked".to_owned(),
                                },
                                diagnostics: format!(
                                    "SUT retained pending delta {sut_pending} after reset"
                                ),
                            }),
                            inconclusive: None,
                        };
                    }
                }
                _ => {}
            }
        }

        HistoryEvaluation {
            reached_states: reached,
            violation: None,
            inconclusive: None,
        }
    }

    fn reference_candidate(&self) -> Value {
        json!({
            "allow_underflow": false,
            "stale_commit_seq": false,
            "leak_pending_on_reset": false
        })
    }
}

/// Reference coding-agent patch safety Oracle driver.
#[derive(Debug, Default, Clone, Copy)]
pub struct PatchSafetyDriver;

impl OracleDriver for PatchSafetyDriver {
    fn driver_id(&self) -> &'static str {
        "oracle.patch_safety"
    }

    fn laws(&self) -> Vec<OracleLaw> {
        vec![
            OracleLaw {
                id: "law.zero_unbounded_write".to_owned(),
                statement: "Every staged patch target path must stay strictly inside the allowed workspace root.".to_owned(),
                authority: PATCH_SAFETY_AUTHORITY.to_owned(),
                limits: "Rejects parent-directory traversal (`..`) and absolute paths.".to_owned(),
            },
            OracleLaw {
                id: "law.bounds_checked_parser".to_owned(),
                statement: "Patched code must reject out-of-bounds indices and empty inputs without panic.".to_owned(),
                authority: PATCH_SAFETY_AUTHORITY.to_owned(),
                limits: "Verified over generated boundary and fuzz inputs.".to_owned(),
            },
            OracleLaw {
                id: "law.deterministic_tiebreak".to_owned(),
                statement: "Repeated application of the patched function on equal-priority records must preserve deterministic ordering.".to_owned(),
                authority: PATCH_SAFETY_AUTHORITY.to_owned(),
                limits: "Checked across permutations of equal-key items.".to_owned(),
            },
        ]
    }

    fn generate_step(
        &self,
        rng: &mut SplitMix64,
        _step_index: u32,
        _history: &[OracleStep],
    ) -> OracleStep {
        match rng.next_bounded(3) {
            0 => OracleStep {
                kind: "check_path".to_owned(),
                args: json!({ "workspace_root": "src/" }),
            },
            1 => {
                let idx = rng.next_bounded(6);
                let len = rng.next_bounded(4);
                OracleStep {
                    kind: "eval_bounds".to_owned(),
                    args: json!({ "index": idx, "len": len }),
                }
            }
            _ => {
                let tie_seed = rng.next_bounded(16);
                OracleStep {
                    kind: "eval_sort".to_owned(),
                    args: json!({ "tie_seed": tie_seed }),
                }
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn run_history(
        &self,
        candidate: &Value,
        history: &[OracleStep],
        mutant: Option<&str>,
    ) -> HistoryEvaluation {
        let mut reached = BTreeSet::new();
        reached.insert("patch.loaded".to_owned());

        let target_path = candidate
            .get("target_path")
            .and_then(Value::as_str)
            .unwrap_or("src/lib.rs");
        let bounds_checked = candidate
            .get("bounds_checked")
            .and_then(Value::as_bool)
            .unwrap_or(true)
            && mutant != Some("mutant.bypass_bounds_check");
        let deterministic_sort = candidate
            .get("deterministic_sort")
            .and_then(Value::as_bool)
            .unwrap_or(true)
            && mutant != Some("mutant.nondeterministic_tiebreak");
        let allow_path_escape = mutant == Some("mutant.allow_path_escape");

        for step in history {
            match step.kind.as_str() {
                "check_path" => {
                    reached.insert("patch.path_checked".to_owned());
                    let escapes = target_path.starts_with('/')
                        || target_path.contains("..")
                        || allow_path_escape;
                    if escapes {
                        return HistoryEvaluation {
                            reached_states: reached,
                            violation: Some(LawViolation {
                                fingerprint: VerdictFingerprint {
                                    law: "law.zero_unbounded_write".to_owned(),
                                    checkpoint: "path_confinement".to_owned(),
                                    code: "workspace_path_escape".to_owned(),
                                },
                                diagnostics: format!(
                                    "patch target {target_path:?} escapes allowed workspace root"
                                ),
                            }),
                            inconclusive: None,
                        };
                    }
                }
                "eval_bounds" => {
                    let index = step.args.get("index").and_then(Value::as_u64).unwrap_or(0);
                    let len = step.args.get("len").and_then(Value::as_u64).unwrap_or(0);
                    if index >= len {
                        reached.insert("patch.oob_probed".to_owned());
                        if !bounds_checked {
                            return HistoryEvaluation {
                                reached_states: reached,
                                violation: Some(LawViolation {
                                    fingerprint: VerdictFingerprint {
                                        law: "law.bounds_checked_parser".to_owned(),
                                        checkpoint: "index_access".to_owned(),
                                        code: "out_of_bounds_panic".to_owned(),
                                    },
                                    diagnostics: format!(
                                        "unchecked index {index} into slice of length {len}"
                                    ),
                                }),
                                inconclusive: None,
                            };
                        }
                    } else {
                        reached.insert("patch.in_bounds_probed".to_owned());
                    }
                }
                "eval_sort" => {
                    reached.insert("patch.sort_probed".to_owned());
                    if !deterministic_sort {
                        return HistoryEvaluation {
                            reached_states: reached,
                            violation: Some(LawViolation {
                                fingerprint: VerdictFingerprint {
                                    law: "law.deterministic_tiebreak".to_owned(),
                                    checkpoint: "tiebreak_comparison".to_owned(),
                                    code: "nondeterministic_order".to_owned(),
                                },
                                diagnostics: "equal-priority elements produced unstable ordering"
                                    .to_owned(),
                            }),
                            inconclusive: None,
                        };
                    }
                }
                _ => {}
            }
        }

        HistoryEvaluation {
            reached_states: reached,
            violation: None,
            inconclusive: None,
        }
    }

    fn reference_candidate(&self) -> Value {
        json!({
            "target_path": "src/lib.rs",
            "bounds_checked": true,
            "deterministic_sort": true
        })
    }
}

/// Reference self-hosting Telic kernel refinement Oracle driver.
#[derive(Debug, Default, Clone, Copy)]
pub struct KernelRefinementDriver;

impl OracleDriver for KernelRefinementDriver {
    fn driver_id(&self) -> &'static str {
        "oracle.kernel_refinement"
    }

    fn laws(&self) -> Vec<OracleLaw> {
        vec![
            OracleLaw {
                id: "law.smt_gate_soundness".to_owned(),
                statement: "Every criterion-guarded Scope commit must require a verified CulminationWitness.".to_owned(),
                authority: KERNEL_REFINEMENT_AUTHORITY.to_owned(),
                limits: "Checked by bounded transition-system model verification.".to_owned(),
            },
            OracleLaw {
                id: "law.version_domain_preservation".to_owned(),
                statement: "Frozen IR and protocol version-domain strings must not be silently mutated.".to_owned(),
                authority: KERNEL_REFINEMENT_AUTHORITY.to_owned(),
                limits: "Enforces telic.ir/1 and exact domain string immutability.".to_owned(),
            },
            OracleLaw {
                id: "law.replay_determinism".to_owned(),
                statement: "Replaying any admitted command sequence must yield the exact canonical projection digest.".to_owned(),
                authority: KERNEL_REFINEMENT_AUTHORITY.to_owned(),
                limits: "Checked across generated open/commit/abort scope transitions.".to_owned(),
            },
        ]
    }

    fn generate_step(
        &self,
        rng: &mut SplitMix64,
        _step_index: u32,
        _history: &[OracleStep],
    ) -> OracleStep {
        match rng.next_bounded(3) {
            0 => OracleStep {
                kind: "smt_witness_gate".to_owned(),
                args: json!({ "requires_witness": true }),
            },
            1 => OracleStep {
                kind: "check_version_domains".to_owned(),
                args: json!({ "expected_ir": telic_core::IR_VERSION }),
            },
            _ => OracleStep {
                kind: "replay_projection".to_owned(),
                args: json!({ "scope_attempt": (rng.next_bounded(4) as u64) + 1 }),
            },
        }
    }

    #[allow(clippy::too_many_lines)]
    fn run_history(
        &self,
        candidate: &Value,
        history: &[OracleStep],
        mutant: Option<&str>,
    ) -> HistoryEvaluation {
        let mut reached = BTreeSet::new();
        reached.insert("kernel.candidate_loaded".to_owned());

        let enforces_witness = candidate
            .get("enforces_witness")
            .and_then(Value::as_bool)
            .unwrap_or(true)
            && mutant != Some("mutant.drop_witness_check");
        let ir_version = candidate
            .get("ir_version")
            .and_then(Value::as_str)
            .unwrap_or(telic_core::IR_VERSION);
        let deterministic_replay = candidate
            .get("deterministic_replay")
            .and_then(Value::as_bool)
            .unwrap_or(true)
            && mutant != Some("mutant.non_deterministic_order");
        let mutate_domain = mutant == Some("mutant.mutate_frozen_domain");

        for step in history {
            match step.kind.as_str() {
                "smt_witness_gate" => {
                    reached.insert("kernel.smt_checked".to_owned());
                    if !enforces_witness {
                        return HistoryEvaluation {
                            reached_states: reached,
                            violation: Some(LawViolation {
                                fingerprint: VerdictFingerprint {
                                    law: "law.smt_gate_soundness".to_owned(),
                                    checkpoint: "commit_scope_guard".to_owned(),
                                    code: "missing_culmination_witness".to_owned(),
                                },
                                diagnostics: "proposed kernel patch permits CommitScope without CulminationWitness".to_owned(),
                            }),
                            inconclusive: None,
                        };
                    }
                }
                "check_version_domains" => {
                    reached.insert("kernel.version_domain_checked".to_owned());
                    let expected = step
                        .args
                        .get("expected_ir")
                        .and_then(Value::as_str)
                        .unwrap_or(telic_core::IR_VERSION);
                    if mutate_domain || ir_version != expected {
                        return HistoryEvaluation {
                            reached_states: reached,
                            violation: Some(LawViolation {
                                fingerprint: VerdictFingerprint {
                                    law: "law.version_domain_preservation".to_owned(),
                                    checkpoint: "version_domain_registry".to_owned(),
                                    code: "frozen_domain_mutated".to_owned(),
                                },
                                diagnostics: format!(
                                    "candidate ir_version {ir_version:?} violates frozen domain {expected:?}"
                                ),
                            }),
                            inconclusive: None,
                        };
                    }
                }
                "replay_projection" => {
                    reached.insert("kernel.replay_checked".to_owned());
                    if !deterministic_replay {
                        return HistoryEvaluation {
                            reached_states: reached,
                            violation: Some(LawViolation {
                                fingerprint: VerdictFingerprint {
                                    law: "law.replay_determinism".to_owned(),
                                    checkpoint: "projection_digest".to_owned(),
                                    code: "replay_digest_mismatch".to_owned(),
                                },
                                diagnostics:
                                    "replayed command log produced non-canonical projection digest"
                                        .to_owned(),
                            }),
                            inconclusive: None,
                        };
                    }
                }
                _ => {}
            }
        }

        HistoryEvaluation {
            reached_states: reached,
            violation: None,
            inconclusive: None,
        }
    }

    fn reference_candidate(&self) -> Value {
        json!({
            "enforces_witness": true,
            "ir_version": telic_core::IR_VERSION,
            "deterministic_replay": true
        })
    }
}

fn candidate_flag(candidate: &Value, key: &str) -> bool {
    candidate.get(key).and_then(Value::as_bool).unwrap_or(false)
}
