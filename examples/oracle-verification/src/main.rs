//! End-to-end Oracle verification example demonstrating Law verification,
//! fingerprint-preserving shrinking, `min_reach` state coverage, and 0 surviving calibration mutants.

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
        return Err(format!("oracle-verification failed: {:?}", report.error).into());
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
    fn oracle_verification_converges_with_zero_surviving_mutants_and_full_reach() {
        let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("telic.yaml");
        let compiled = compile_manifest(&manifest_path, &[]).expect("manifest compiles");
        assert_eq!(compiled.imports, vec!["telic/oracle@1.0.0"]);

        let ledger = DispatchLedger::new();
        let report = apply_manifest_with_ledger(&compiled, &ApplyOptions::default(), &ledger)
            .expect("apply executes");
        assert!(report.is_success(), "expected success: {report:?}");
        assert_eq!(report.attempts, 2);
        assert_eq!(report.calibration_mutants_killed.len(), 3);
        assert!(report.calibration_mutants_survived.is_empty());
        assert!(
            report
                .reached_states
                .contains(&"state.committed".to_owned())
        );
        assert!(report.witness.is_some());

        // Attempt 1 was aborted before commit; only Attempt 2's effect dispatched.
        let dispatched = ledger.entries();
        assert_eq!(dispatched.len(), 1);
        assert_eq!(dispatched[0].2["candidate_id"], "ledger-v2-fixed");
    }
}
