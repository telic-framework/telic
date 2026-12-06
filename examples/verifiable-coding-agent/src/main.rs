//! Verifiable coding agent example with hermetic patch proposal, independent Oracle
//! verification (`independent_binding: true`), `on_scope_commit` zero-write rejection on
//! Attempt 1, convergence via `attempt_ctx.prior_verdicts[0]` on Attempt 2, and durable
//! `SQLite` crash/reopen fault verification.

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
        return Err(format!("verifiable-coding-agent failed: {:?}", report.error).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;
    use telic_core::{CulminationWitness, Machine};
    use telic_durable::DurableStore;
    use telic_manifest::{
        ApplyOptions, DispatchLedger, apply_manifest_with_ledger, compile_manifest,
    };
    use telic_store_sqlite::SqliteStore;
    use tempfile::tempdir;

    #[test]
    fn coding_agent_rejects_buggy_attempt_1_with_zero_writes_and_commits_attempt_2_once() {
        let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("telic.yaml");
        let compiled = compile_manifest(&manifest_path, &[]).expect("manifest compiles");
        assert_eq!(
            compiled.imports,
            vec!["telic/oracle@1.0.0", "telic/coding-agent@1.0.0"]
        );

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

        // Attempt 1 staged `workspace.apply_patch` (`on_scope_commit`), was rejected by the
        // independent Oracle, and aborted with 0 writes. Only Attempt 2 dispatched once.
        let dispatched = ledger.entries();
        assert_eq!(dispatched.len(), 1);
        assert_eq!(dispatched[0].0, "workspace.apply_patch");
        assert_eq!(dispatched[0].2["patch_id"], "patch-attempt-2");
        assert_eq!(dispatched[0].2["bounds_checked"], true);
        assert_eq!(dispatched[0].2["repaired_from_prior_verdict"], true);
    }

    #[test]
    fn sqlite_durable_crash_reopen_preserves_witness_and_replay_determinism() {
        let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("telic.yaml");
        let compiled = compile_manifest(&manifest_path, &[]).expect("manifest compiles");

        let dir = tempdir().expect("tempdir");
        let db_path = dir.path().join("coding-agent.sqlite");
        let run_id = "run:coding-agent-sqlite-crash-test".to_owned();
        let ledger = DispatchLedger::new();

        {
            let opts = ApplyOptions {
                input: json!({}),
                store_override: Some(format!("sqlite:{}", db_path.display())),
                run_id: Some(run_id.clone()),
            };
            let report = apply_manifest_with_ledger(&compiled, &opts, &ledger)
                .expect("durable sqlite apply runs");
            assert!(report.is_success(), "expected durable success: {report:?}");
            assert_eq!(report.attempts, 2);
            assert!(report.witness.is_some());
        }
        // Simulated process crash: runtime & writable SqliteStore dropped above.

        // Reopen cold from SQLite in read-only audit mode and verify complete replay & witness.
        let mut reopened =
            SqliteStore::open_read_only(&db_path, "manifest-apply").expect("reopen sqlite");
        let stored = reopened
            .load_full_audit()
            .expect("load full audit")
            .expect("persisted state exists");
        stored.verify().expect("stored state root verifies");

        let machine = Machine::restore(stored.state.machine).expect("machine restores");
        machine
            .verify_replay()
            .expect("deterministic replay passes");

        let run = machine
            .projection()
            .runs
            .get(&run_id)
            .expect("run projection present after reopen");
        let committed_witness = run
            .scopes
            .values()
            .find_map(|scope| scope.witness.as_ref())
            .expect("persisted culmination witness ref exists");
        let record = machine
            .artifact(committed_witness)
            .expect("witness artifact retained");
        let decoded = CulminationWitness::decode_and_verify(&record.bytes)
            .expect("persisted witness verifies");
        assert_eq!(decoded.scope_attempt, 2);
        assert!(decoded.independent_binding);
        assert!(
            decoded
                .body_providers
                .is_disjoint(&decoded.criterion_providers)
        );

        // Exactly one external write dispatched across the entire durable run.
        assert_eq!(ledger.entries().len(), 1);
    }
}
