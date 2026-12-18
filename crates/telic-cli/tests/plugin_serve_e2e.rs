//! End-to-end zero-glue CLI tests for `telic plugin-serve cli-agent` +
//! `telic plugin-serve command-oracle` (with 4-state mutation calibration) +
//! workspace auto-discovery (`telic apply`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use tempfile::tempdir;

fn telic_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_telic"))
}

fn init_target_repo(repo_root: &Path) {
    let run = |args: &[&str]| {
        let out = Command::new("git")
            .arg("-C")
            .arg(repo_root)
            .args(args)
            .output()
            .expect("git");
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    run(&["init"]);
    run(&["config", "user.email", "telic@example.com"]);
    run(&["config", "user.name", "Telic CI"]);
    fs::write(repo_root.join(".gitignore"), "*.tmp\n.telic/\n").expect("write .gitignore");
    fs::write(repo_root.join("lib.txt"), "baseline=ok\ntarget=pending\n").expect("write lib.txt");
    fs::write(
        repo_root.join("verify.sh"),
        r"#!/bin/sh
set -eu
grep -q '^baseline=ok$' lib.txt
if [ -f feature.txt ]; then
  grep -q '^feature=ready$' feature.txt
fi
",
    )
    .expect("write verify.sh");
    run(&["add", ".gitignore", "lib.txt", "verify.sh"]);
    run(&["commit", "-m", "initial clean baseline"]);
}

#[test]
#[allow(clippy::too_many_lines)]
fn zero_glue_cli_agent_and_command_oracle_calibrate_converge_and_fail_closed_on_unviable() {
    let dir = tempdir().expect("tempdir");
    let repo_root = fs::canonicalize(dir.path()).expect("canon repo root");
    init_target_repo(&repo_root);

    let tools_dir = tempdir().expect("tools dir");
    let mock_agent = tools_dir.path().join("mock-agent.sh");
    // Attempt 1 writes broken feature.txt -> verify.sh fails;
    // Attempt 2 sees prior verdict in stdin prompt and writes valid feature.txt!
    fs::write(
        &mock_agent,
        r#"#!/bin/sh
set -eu
PROMPT=$(cat)
if [ "${TELIC_ATTEMPT:-1}" = "1" ]; then
  printf 'feature=broken\n' > feature.txt
else
  printf '%s\n' "$PROMPT" | grep -q 'Prior oracle verdicts to repair'
  printf 'feature=ready\n' > feature.txt
fi
printf 'ignored\n' > scratch.tmp
"#,
    )
    .expect("write mock agent");

    let telic_dir = repo_root.join("telic");
    fs::create_dir_all(&telic_dir).expect("create telic/");

    let good_mutants = telic_dir.join("mutants-good.yaml");
    fs::write(
        &good_mutants,
        r#"
gate_command: ["sh", "./verify.sh"]
mutants:
  - id: mutant.break_baseline
    replace:
      file: lib.txt
      find: "baseline=ok"
      replace: "baseline=corrupted"
"#,
    )
    .expect("write good mutants");

    let unviable_mutants = telic_dir.join("mutants-unviable.yaml");
    fs::write(
        &unviable_mutants,
        r#"
gate_command: ["sh", "./verify.sh"]
mutants:
  - id: mutant.break_baseline
    replace:
      file: lib.txt
      find: "baseline=ok"
      replace: "baseline=corrupted"
  - id: mutant.unviable_missing_pattern
    replace:
      file: lib.txt
      find: "pattern_does_not_exist"
      replace: "anything"
"#,
    )
    .expect("write unviable mutants");

    let packages_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packages");
    let flow_path = telic_dir.join("converge.yaml");
    let flow_yaml = r#"manifest_version: "telic.manifest/1"
name: e2e.zero-glue-converge
imports:
  - "telic/oracle@1"
  - "telic/coding-agent@1"
flow:
  entry: main
  definitions:
    - id: main
      body:
        steps:
          - id: converge_scope
            op: scope
            convergence:
              max_attempts: 3
              context_bind: attempt_ctx
            body:
              steps:
                - id: propose
                  op: call
                  component: coding_agent.propose_patch
                  input:
                    task: $input
                    attempt_ctx: $attempt_ctx
                  bind: proposed
                - id: apply_patch
                  op: effect
                  effect: workspace.apply_patch
                  occurrence: "apply-once"
                  input: $proposed
              result: $proposed
            criterion:
              independent_binding: true
              steps:
                - id: verify_gate
                  op: call
                  component: oracle.verify_command
                  input:
                    check_id: "repo.verify_sh"
                    scope_envelope: $input
                  bind: verdict
              result: $verdict
            bind: committed
        result: $committed
bindings:
  providers:
    - provider_id: cli-agent
      implementation_id: telic.plugin.worktree-coding-agent
      revision: worktree-coding-agent-v1
      command:
        - "__TELIC__"
        - "plugin-serve"
        - "cli-agent"
        - "--prompt-mode"
        - "stdin"
        - "--exec-argv"
        - "sh"
        - "--exec-argv"
        - "__AGENT__"
      timeout_ms: 30000
      components: [coding_agent.propose_patch]
      effects: [workspace.apply_patch]
      can_reconcile: true
    - provider_id: command-oracle
      implementation_id: telic.plugin.oracle-runner
      revision: oracle-runner-v1
      command:
        - "__TELIC__"
        - "plugin-serve"
        - "command-oracle"
        - "--gate-argv"
        - "sh"
        - "--gate-argv"
        - "./verify.sh"
        - "--repo-root"
        - "__REPO__"
        - "--mutants-file"
        - "__MUTANTS__"
      timeout_ms: 30000
      components: [oracle.verify_command, oracle.calibrate]
      effects: []
      can_reconcile: false
policy:
  mode: durable
  calibration_mutants:
    - mutant.break_baseline
  min_reach:
    - state.command_gate_passed
"#
    .replace("__TELIC__", &telic_bin().display().to_string())
    .replace("__AGENT__", &mock_agent.display().to_string())
    .replace("__REPO__", &repo_root.display().to_string())
    .replace("__MUTANTS__", &good_mutants.display().to_string());
    fs::write(&flow_path, &flow_yaml).expect("write converge.yaml");

    let unviable_flow_path = telic_dir.join("unviable.yaml");
    let unviable_yaml = flow_yaml
        .replace(
            &good_mutants.display().to_string(),
            &unviable_mutants.display().to_string(),
        )
        .replace(
            "    - mutant.break_baseline",
            "    - mutant.break_baseline\n    - mutant.unviable_missing_pattern",
        );
    fs::write(&unviable_flow_path, unviable_yaml).expect("write unviable.yaml");

    let ws_yaml = r#"workspace: zero-glue-test
default_workflow: converge
workflows:
  converge:
    manifest: telic/converge.yaml
    kind: convergence
  unviable_gate:
    manifest: telic/unviable.yaml
    kind: convergence
package_dirs:
  - "__PACKAGES__"
state_dir: .telic
"#
    .replace("__PACKAGES__", &packages_dir.display().to_string());
    fs::write(telic_dir.join("workspace.yaml"), ws_yaml).expect("write workspace.yaml");

    let input_arg = json!({
        "task_id": "zero-glue-task-1",
        "repo_root": repo_root.display().to_string(),
        "prompt": "Create feature.txt with feature=ready"
    })
    .to_string();

    // 1. Unviable calibration mutant MUST fail closed BEFORE Scope.body executes (attempts == 0).
    let blocked = Command::new(telic_bin())
        .args([
            "apply",
            "--workflow",
            "unviable_gate",
            "--run-id",
            "run:unviable-blocked",
            "--input",
            &input_arg,
        ])
        .current_dir(&repo_root)
        .output()
        .expect("apply unviable_gate");
    assert!(
        !blocked.status.success(),
        "unviable calibration mutant must fail closed"
    );
    let blocked_report: Value =
        serde_json::from_slice(&blocked.stdout).expect("valid ApplyReport json");
    assert_eq!(blocked_report["outcome"], "calibration_failed");
    assert_eq!(blocked_report["attempts"], 0);
    assert!(
        blocked_report["error"]
            .as_str()
            .is_some_and(|e| e.contains("unviable")),
        "expected unviable error, got: {blocked_report}"
    );
    assert!(!repo_root.join("feature.txt").exists());

    // 2. Passing calibration -> Attempt 1 rejected -> Attempt 2 converges & applies feature.txt!
    let ok_out = Command::new(telic_bin())
        .args([
            "apply",
            "--run-id",
            "run:zero-glue-converged",
            "--input",
            &input_arg,
        ])
        .current_dir(&repo_root)
        .output()
        .expect("apply converge");
    assert!(
        ok_out.status.success(),
        "zero-glue apply failed: stdout={} stderr={}",
        String::from_utf8_lossy(&ok_out.stdout),
        String::from_utf8_lossy(&ok_out.stderr)
    );
    let report: Value = serde_json::from_slice(&ok_out.stdout).expect("valid ApplyReport");
    assert_eq!(report["outcome"], "completed");
    assert_eq!(report["attempts"], 2);
    assert_eq!(
        report["calibration_mutants_killed"],
        json!(["mutant.break_baseline"])
    );
    assert_eq!(report["calibration_mutants_survived"], json!([]));
    assert!(report["witness"].is_object());
    assert_eq!(
        fs::read_to_string(repo_root.join("feature.txt")).expect("read feature.txt"),
        "feature=ready\n"
    );
    assert!(
        !repo_root.join("scratch.tmp").exists(),
        "gitignored file must not leak into main repo"
    );
}
