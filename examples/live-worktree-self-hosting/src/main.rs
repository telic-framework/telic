//! Live subprocess-plugin and Git-worktree self-hosting example.
//!
//! Spawns two real external `telic plugin-serve` OS subprocesses (`worktree-agent` and
//! `oracle-runner`) with strict `independent_binding: true` enforcement:
//! - Attempt 1 stages a broken edit in a detached `git worktree`; `./verify.sh` exits non-zero,
//!   so `on_scope_commit` guarantees zero writes to the main repository.
//! - Attempt 2 stages a valid edit in a detached `git worktree`; `./verify.sh` exits 0, the
//!   scope commits with a verified `CulminationWitness`, `workspace.apply_patch` runs
//!   `git apply --index` once, writes `.git/telic-applied/<hash>.json`, and prunes worktrees.

#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::json;
use telic_manifest::{ApplyOptions, DispatchLedger, apply_manifest_with_ledger, compile_manifest};
use tempfile::tempdir;

fn main() {
    if let Err(err) = run() {
        eprintln!("{err}");
        std::process::exit(2);
    }
}

fn init_sample_git_repo(repo_root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    run_git(repo_root, &["init"])?;
    run_git(repo_root, &["config", "user.email", "telic@example.com"])?;
    run_git(repo_root, &["config", "user.name", "Telic CI"])?;
    fs::write(repo_root.join("lib.txt"), "value=0\n")?;
    fs::write(
        repo_root.join("verify.sh"),
        "#!/bin/sh\nset -eu\ngrep -q '^value=42$' lib.txt\n",
    )?;
    run_git(repo_root, &["add", "lib.txt", "verify.sh"])?;
    run_git(repo_root, &["commit", "-m", "initial commit"])?;
    Ok(())
}

fn run_git(cwd: &Path, args: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    let out = Command::new("git").arg("-C").arg(cwd).args(args).output()?;
    if !out.status.success() {
        return Err(format!(
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )
        .into());
    }
    Ok(())
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempdir()?;
    init_sample_git_repo(dir.path())?;
    let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("telic.yaml");
    let compiled = compile_manifest(&manifest_path, &[])?;
    let ledger = DispatchLedger::new();
    let options = ApplyOptions {
        input: json!({
            "repo_root": dir.path().display().to_string(),
            "candidates": [
                { "files": { "lib.txt": "value=13\n" } },
                { "files": { "lib.txt": "value=42\n" } }
            ]
        }),
        ..ApplyOptions::default()
    };
    let report = apply_manifest_with_ledger(&compiled, &options, &ledger)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    if !report.is_success() {
        return Err(format!("live-worktree-self-hosting failed: {:?}", report.error).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use serde_json::json;
    use telic_manifest::{
        ApplyOptions, DispatchLedger, apply_manifest_with_ledger, compile_manifest,
    };
    use tempfile::tempdir;

    use super::init_sample_git_repo;

    #[test]
    fn live_subprocess_worktree_rejects_broken_attempt_and_applies_verified_patch() {
        let dir = tempdir().expect("create temp git repo");
        init_sample_git_repo(dir.path()).expect("init sample git repo");

        let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("telic.yaml");
        let compiled = compile_manifest(&manifest_path, &[]).expect("manifest compiles");
        assert_eq!(
            compiled.imports,
            vec![
                "telic/oracle@1.0.0".to_owned(),
                "telic/coding-agent@1.0.0".to_owned(),
            ]
        );
        assert!(compiled.provider_execs.contains_key("worktree-agent"));
        assert!(compiled.provider_execs.contains_key("oracle-runner"));

        let ledger = DispatchLedger::new();
        let options = ApplyOptions {
            input: json!({
                "repo_root": dir.path().display().to_string(),
                "candidates": [
                    { "files": { "lib.txt": "value=13\n" } },
                    { "files": { "lib.txt": "value=42\n" } }
                ]
            }),
            ..ApplyOptions::default()
        };
        let report =
            apply_manifest_with_ledger(&compiled, &options, &ledger).expect("apply succeeds");
        assert!(report.is_success(), "expected success: {report:?}");
        assert_eq!(report.attempts, 2);

        let witness = report.witness.expect("culmination witness present");
        assert!(witness.independent_binding);
        assert!(
            witness
                .body_providers
                .is_disjoint(&witness.criterion_providers)
        );

        // Exactly one effect dispatched after Attempt 2 passed ./verify.sh.
        let dispatched = ledger.entries();
        assert_eq!(dispatched.len(), 1);
        assert_eq!(dispatched[0].0, "workspace.apply_patch");

        // Main repository now holds Attempt 2's verified edit and an idempotency receipt.
        let final_content = fs::read_to_string(dir.path().join("lib.txt")).expect("read lib.txt");
        assert_eq!(final_content, "value=42\n");
        let receipts: Vec<_> = fs::read_dir(dir.path().join(".git/telic-applied"))
            .expect("receipt dir exists")
            .collect();
        assert_eq!(receipts.len(), 1);
        assert!(
            !dir.path().join(".git/telic-worktrees").exists(),
            "temporary worktrees should be cleaned up after commit"
        );
    }

    #[test]
    fn failed_worktree_convergence_leaves_main_repo_untouched() {
        let dir = tempdir().expect("create temp git repo");
        init_sample_git_repo(dir.path()).expect("init sample git repo");

        let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("telic.yaml");
        let compiled = compile_manifest(&manifest_path, &[]).expect("manifest compiles");
        let ledger = DispatchLedger::new();
        let options = ApplyOptions {
            input: json!({
                "repo_root": dir.path().display().to_string(),
                "candidates": [
                    { "files": { "lib.txt": "value=13\n" } }
                ]
            }),
            ..ApplyOptions::default()
        };
        let report =
            apply_manifest_with_ledger(&compiled, &options, &ledger).expect("apply returns report");
        assert!(!report.is_success());
        assert!(
            ledger.entries().is_empty(),
            "0 effects dispatched on failure"
        );
        let content = fs::read_to_string(dir.path().join("lib.txt")).expect("read lib.txt");
        assert_eq!(
            content, "value=0\n",
            "main repo must remain completely unmodified when criterion fails"
        );
    }
}
