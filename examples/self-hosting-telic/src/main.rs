//! Self-hosting Telic example: Telic maintaining Telic under independent formal verification.
//!
//! `Scope.body` proposes a kernel change and stages `repo.publish_candidate` (`on_scope_commit`).
//! Independent `Scope.criterion` (`independent_binding: true`) runs the SMT witness gate,
//! frozen version-domain check, and replay-determinism refinement oracle.
//! Attempt 1's broken patch is rejected with 0 writes; Attempt 2 converges and commits with a
//! verified `CulminationWitness`.

#![forbid(unsafe_code)]

use std::path::Path;

use telic_manifest::{ApplyOptions, DispatchLedger, apply_manifest_with_ledger, compile_manifest};

fn main() {
    if let Err(err) = run() {
        eprintln!("{err}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("telic.yaml");
    let compiled = compile_manifest(&manifest_path, &[])?;
    let ledger = DispatchLedger::new();
    let report = apply_manifest_with_ledger(&compiled, &ApplyOptions::default(), &ledger)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    if !report.is_success() {
        return Err(format!("self-hosting-telic failed: {:?}", report.error).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use telic_manifest::{
        ApplyOptions, DispatchLedger, apply_manifest_with_ledger, compile_manifest,
    };

    #[test]
    fn self_hosting_telic_rejects_broken_kernel_patch_and_commits_verified_patch() {
        let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("telic.yaml");
        let compiled = compile_manifest(&manifest_path, &[]).expect("manifest compiles");

        let ledger = DispatchLedger::new();
        let report = apply_manifest_with_ledger(&compiled, &ApplyOptions::default(), &ledger)
            .expect("apply runs");
        assert!(report.is_success(), "expected success: {report:?}");
        assert_eq!(report.attempts, 2);
        assert_eq!(report.calibration_mutants_killed.len(), 3);
        assert!(report.calibration_mutants_survived.is_empty());

        let witness = report.witness.expect("culmination witness present");
        assert!(witness.independent_binding);
        assert!(
            witness
                .body_providers
                .is_disjoint(&witness.criterion_providers)
        );

        // Attempt 1's broken kernel change was aborted with 0 writes; only Attempt 2 dispatched.
        let dispatched = ledger.entries();
        assert_eq!(dispatched.len(), 1);
        assert_eq!(dispatched[0].0, "repo.publish_candidate");
        assert_eq!(dispatched[0].2["change_id"], "kernel-change-2-verified");
        assert_eq!(dispatched[0].2["repaired_from_prior_verdict"], true);
    }
}
