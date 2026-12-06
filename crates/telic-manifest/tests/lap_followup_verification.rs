//! End-to-end executable Telic verification test for `examples/lap-followup-verification/telic.yaml`.

use std::path::PathBuf;

use telic_manifest::{ApplyOptions, DispatchLedger, apply_manifest_with_ledger, compile_manifest};
use tempfile::tempdir;

#[test]
fn lap_followup_verification_manifest_converges_durably_with_all_mutants_killed() {
    let manifest_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/lap-followup-verification/telic.yaml");
    assert!(
        manifest_path.is_file(),
        "expected LAP follow-up verification manifest at {}",
        manifest_path.display()
    );

    let compiled = compile_manifest(&manifest_path, &[]).expect("compile lap-followup manifest");
    let dir = tempdir().expect("create tempdir");
    let store_path = dir.path().join("lap-followup-state.db");
    let ledger = DispatchLedger::new();

    let report = apply_manifest_with_ledger(
        &compiled,
        &ApplyOptions {
            run_id: Some("run:test:lap-followup-verification".to_owned()),
            store_override: Some(format!("sqlite:{}", store_path.display())),
            ..ApplyOptions::default()
        },
        &ledger,
    )
    .expect("apply lap-followup manifest");

    assert_eq!(
        report.outcome, "completed",
        "expected completed outcome, got {:?} (error: {:?})",
        report.outcome, report.error
    );
    assert_eq!(report.calibration_mutants_killed.len(), 7);
    assert!(
        report.calibration_mutants_survived.is_empty(),
        "expected 0 surviving mutants, got {:?}",
        report.calibration_mutants_survived
    );
    assert_eq!(
        report.attempts, 2,
        "expected Attempt 1 rejection + Attempt 2 repair convergence"
    );

    let witness = report
        .witness
        .as_ref()
        .expect("expected admitted CulminationWitness");
    assert!(
        witness.independent_binding,
        "expected independent_binding == true"
    );

    for tag in [
        "followup.delegation_subscribed",
        "followup.progress_throttled",
        "followup.blocked_handled",
        "followup.delivery_vs_read_checked",
        "followup.repair_resubscribed",
        "followup.dedup_coalesced",
        "followup.cancelled_cleanly",
        "followup.real_agents_probed",
    ] {
        assert!(
            report.reached_states.iter().any(|s| s == tag),
            "missing required min_reach tag {tag:?} in {:?}",
            report.reached_states
        );
    }

    // Attempt 1 staged `lap_followup.certify_behavior` must have been cancelled pre-release;
    // only Attempt 2's verified candidate may dispatch on scope commit.
    let dispatches = ledger.entries();
    assert_eq!(
        dispatches.len(),
        1,
        "expected exactly 1 on_scope_commit dispatch, got {dispatches:?}"
    );
    assert_eq!(dispatches[0].0, "lap_followup.certify_behavior");
    assert_eq!(
        dispatches[0].2.get("candidate_id").and_then(|v| v.as_str()),
        Some("lap-followup-policy-v2-verified")
    );
}
