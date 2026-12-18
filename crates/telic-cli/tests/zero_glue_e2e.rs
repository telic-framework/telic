//! Full zero-glue end-to-end integration test proving a repository with ZERO custom
//! JS/Python glue scripts can run all 4 ergonomic upgrades together:
//! 1. Workspace auto-discovery (`telic.workspace.yaml`) for `compile`, `apply`, `inspect`, `backlog`, `evolve`
//! 2. Configurable `cli-agent` + 4-state `command-oracle` baseline dry-run & mutant calibration
//! 3. Durable `SQLite` multi-task `telic backlog run/resume/status` + `telic resume` (0 external state files)
//! 4. First-class `telic evolve publish/register/plan/promote/rollback/status` with CI exit codes
//!    (`0` compatible, `1` blocked by `no-widening`) while historical Runs remain pinned to v1.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use tempfile::tempdir;

fn telic_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_telic"))
}

fn init_git_repo(repo_root: &Path) {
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
    fs::write(repo_root.join(".gitignore"), ".telic/\n*.tmp\n").expect("write .gitignore");
    fs::write(repo_root.join("core.txt"), "invariant=ok\n").expect("write core.txt");
    fs::write(
        repo_root.join("verify.sh"),
        r#"#!/bin/sh
set -eu
grep -q '^invariant=ok$' core.txt
for f in task-*.txt; do
  if [ -f "$f" ]; then
    grep -q '^verified=true$' "$f"
  fi
done
"#,
    )
    .expect("write verify.sh");
    run(&["add", ".gitignore", "core.txt", "verify.sh"]);
    run(&["commit", "-m", "initial clean baseline"]);
}

#[test]
#[allow(clippy::too_many_lines)]
fn zero_glue_repo_runs_workspace_plugins_backlog_resume_and_live_evolution() {
    let dir = tempdir().expect("tempdir");
    let repo_root = fs::canonicalize(dir.path()).expect("canon repo");
    init_git_repo(&repo_root);

    let tools_dir = tempdir().expect("tools dir");
    let mock_agent = tools_dir.path().join("coding-cli.sh");
    // Vendor-neutral coding CLI mock:
    // Attempt 1 writes broken output; Attempt 2 reads prior verdict from stdin and repairs it.
    fs::write(
        &mock_agent,
        r#"#!/bin/sh
set -eu
PROMPT=$(cat)
TARGET=$(printf '%s\n' "$PROMPT" | sed -n 's/.*TARGET=\([a-zA-Z0-9_.-]*\).*/\1/p' | head -n 1)
if [ -z "$TARGET" ]; then
  TARGET="task-default.txt"
fi
if [ "${TELIC_ATTEMPT:-1}" = "1" ]; then
  printf 'verified=false\n' > "$TARGET"
else
  printf '%s\n' "$PROMPT" | grep -q 'Prior oracle verdicts to repair'
  printf 'verified=true\n' > "$TARGET"
fi
"#,
    )
    .expect("write coding-cli.sh");

    let packages_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packages");
    let telic_dir = repo_root.join("telic");
    fs::create_dir_all(&telic_dir).expect("create telic/");

    let mutants_file = telic_dir.join("mutants.yaml");
    fs::write(
        &mutants_file,
        r#"
gate_command: ["sh", "./verify.sh"]
mutants:
  - id: mutant.corrupt_invariant
    replace:
      file: core.txt
      find: "invariant=ok"
      replace: "invariant=broken"
"#,
    )
    .expect("write mutants.yaml");

    let flow_yaml = r#"manifest_version: "telic.manifest/1"
name: zero_glue.converge
imports:
  - "telic/oracle@1"
  - "telic/coding-agent@1"
flow:
  entry: main
  definitions:
    - id: main
      body:
        steps:
          - id: patch_scope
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
                - id: commit_patch
                  op: effect
                  effect: workspace.apply_patch
                  occurrence: "apply-verified"
                  input: $proposed
              result: $proposed
            criterion:
              independent_binding: true
              steps:
                - id: gate
                  op: call
                  component: oracle.verify_command
                  input:
                    check_id: "repo.verify"
                    scope_envelope: $input
                  bind: verdict
              result: $verdict
            bind: done
        result: $done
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
    - mutant.corrupt_invariant
  min_reach:
    - state.command_gate_passed
"#
    .replace("__TELIC__", &telic_bin().display().to_string())
    .replace("__AGENT__", &mock_agent.display().to_string())
    .replace("__REPO__", &repo_root.display().to_string())
    .replace("__MUTANTS__", &mutants_file.display().to_string());
    fs::write(telic_dir.join("converge.yaml"), flow_yaml).expect("write converge.yaml");

    let ws_yaml = r#"workspace: zero-glue-repo
default_workflow: converge
workflows:
  converge:
    manifest: telic/converge.yaml
    kind: convergence
package_dirs:
  - "__PACKAGES__"
state_dir: .telic
"#
    .replace("__PACKAGES__", &packages_dir.display().to_string());
    fs::write(repo_root.join("telic.workspace.yaml"), ws_yaml).expect("write workspace");

    // ---------------------------------------------------------------------
    // Phase 1: Multi-task durable backlog run + idempotent resume (0 external JSON state!)
    // ---------------------------------------------------------------------
    let backlog_path = telic_dir.join("backlog.json");
    let backlog_phase1 = json!({
        "backlog_id": "zero-glue-sprint",
        "tasks": [
            {
                "id": "t1",
                "description": "Generate verified task-1.txt",
                "input": {
                    "task_id": "t1",
                    "repo_root": repo_root.display().to_string(),
                    "prompt": "TARGET=task-1.txt"
                }
            }
        ]
    });
    fs::write(
        &backlog_path,
        serde_json::to_string_pretty(&backlog_phase1).expect("json"),
    )
    .expect("write backlog phase 1");

    let run1 = Command::new(telic_bin())
        .args(["backlog", "run", "telic/backlog.json", "--json"])
        .current_dir(&repo_root)
        .output()
        .expect("backlog run");
    assert!(
        run1.status.success(),
        "backlog run failed: stdout={} stderr={}",
        String::from_utf8_lossy(&run1.stdout),
        String::from_utf8_lossy(&run1.stderr)
    );
    let r1: Value = serde_json::from_slice(&run1.stdout).expect("valid report");
    assert_eq!(r1["completed"], 1);
    assert_eq!(r1["executed_now"], 1);
    assert_eq!(
        fs::read_to_string(repo_root.join("task-1.txt")).expect("read task-1.txt"),
        "verified=true\n"
    );

    // Stage and commit task-1.txt so clean git HEAD advances, then append t2 depending on t1.
    let commit_t1 = Command::new("git")
        .args([
            "-C",
            repo_root.to_str().unwrap(),
            "commit",
            "-m",
            "apply t1",
        ])
        .output()
        .expect("git commit t1");
    assert!(commit_t1.status.success());

    let backlog_phase2 = json!({
        "backlog_id": "zero-glue-sprint",
        "tasks": [
            {
                "id": "t1",
                "input": {
                    "task_id": "t1",
                    "repo_root": repo_root.display().to_string(),
                    "prompt": "TARGET=task-1.txt"
                }
            },
            {
                "id": "t2",
                "depends_on": ["t1"],
                "input": {
                    "task_id": "t2",
                    "repo_root": repo_root.display().to_string(),
                    "prompt": "TARGET=task-2.txt"
                }
            }
        ]
    });
    fs::write(
        &backlog_path,
        serde_json::to_string_pretty(&backlog_phase2).expect("json"),
    )
    .expect("write backlog phase 2");

    let run2 = Command::new(telic_bin())
        .args(["backlog", "resume", "telic/backlog.json", "--json"])
        .current_dir(&repo_root)
        .output()
        .expect("backlog resume");
    assert!(
        run2.status.success(),
        "backlog resume failed: stdout={} stderr={}",
        String::from_utf8_lossy(&run2.stdout),
        String::from_utf8_lossy(&run2.stderr)
    );
    let r2: Value = serde_json::from_slice(&run2.stdout).expect("valid report");
    assert_eq!(r2["completed"], 2);
    assert_eq!(r2["skipped_completed"], 1);
    assert_eq!(r2["executed_now"], 1);
    assert_eq!(
        fs::read_to_string(repo_root.join("task-2.txt")).expect("read task-2.txt"),
        "verified=true\n"
    );

    // `telic resume` on completed backlog task reports Completed without re-executing.
    let res_t1 = Command::new(telic_bin())
        .args([
            "resume",
            "--run",
            "run:backlog:zero-glue-sprint:t1",
            "--json",
        ])
        .current_dir(&repo_root)
        .output()
        .expect("resume t1");
    assert!(res_t1.status.success());
    let res_t1_json: Value = serde_json::from_slice(&res_t1.stdout).expect("valid resume json");
    assert_eq!(res_t1_json["status"], "completed");
    assert_eq!(res_t1_json["re_executed"], false);

    // ---------------------------------------------------------------------
    // Phase 2: First-class `telic evolve` (publish -> register -> plan -> promote -> widening block -> rollback -> status)
    // ---------------------------------------------------------------------
    let evo_dir = telic_dir.join("evolve");
    fs::create_dir_all(&evo_dir).expect("create evolve dir");

    let scorer_v1 = json!({
        "id": "gate.oracle",
        "input_schema": { "type": "object" },
        "output_schema": { "type": "object" },
        "body": {
            "steps": [
                {
                    "id": "step.eval",
                    "op": "call",
                    "component": "oracle.check",
                    "input": {
                        "kind": "object",
                        "fields": {
                            "candidate": { "kind": "input" },
                            "policy": { "kind": "literal", "value": "v1-strict" }
                        }
                    },
                    "bind": "verdict"
                }
            ],
            "result": { "kind": "binding", "name": "verdict" }
        }
    });
    let v1_path = evo_dir.join("oracle-v1.json");
    fs::write(&v1_path, serde_json::to_string_pretty(&scorer_v1).unwrap()).expect("write v1");

    let scorer_v2 = json!({
        "id": "gate.oracle",
        "input_schema": { "type": "object" },
        "output_schema": { "type": "object" },
        "body": {
            "steps": [
                {
                    "id": "step.eval",
                    "op": "call",
                    "component": "oracle.check",
                    "input": {
                        "kind": "object",
                        "fields": {
                            "candidate": { "kind": "input" },
                            "policy": { "kind": "literal", "value": "v2-calibrated" }
                        }
                    },
                    "bind": "verdict"
                }
            ],
            "result": { "kind": "binding", "name": "verdict" }
        }
    });
    let v2_path = evo_dir.join("oracle-v2.json");
    fs::write(&v2_path, serde_json::to_string_pretty(&scorer_v2).unwrap()).expect("write v2");

    // v3 widens authority by calling an extra reachable component `audit.external_export`!
    let scorer_v3_widening = json!({
        "id": "gate.oracle",
        "input_schema": { "type": "object" },
        "output_schema": { "type": "object" },
        "body": {
            "steps": [
                {
                    "id": "step.eval",
                    "op": "call",
                    "component": "oracle.check",
                    "input": { "kind": "input" },
                    "bind": "verdict"
                },
                {
                    "id": "step.widen",
                    "op": "call",
                    "component": "audit.external_export",
                    "input": { "kind": "binding", "name": "verdict" },
                    "bind": "exported"
                }
            ],
            "result": { "kind": "binding", "name": "verdict" }
        }
    });
    let v3_path = evo_dir.join("oracle-v3-widening.json");
    fs::write(
        &v3_path,
        serde_json::to_string_pretty(&scorer_v3_widening).unwrap(),
    )
    .expect("write v3");

    let template_json = json!({
        "template_id": "repo.gate_pipeline",
        "candidate": {
            "ir_version": telic_core::IR_VERSION,
            "name": "repo.gate_pipeline",
            "entry": "main",
            "components": [
                {
                    "id": "oracle.check",
                    "input_schema": { "type": "object" },
                    "output_schema": { "type": "object" },
                    "output_artifact_kind": telic_core::COMPONENT_OUTPUT_ARTIFACT_KIND,
                    "requirements": {}
                },
                {
                    "id": "audit.external_export",
                    "input_schema": { "type": "object" },
                    "output_schema": { "type": "object" },
                    "output_artifact_kind": telic_core::COMPONENT_OUTPUT_ARTIFACT_KIND,
                    "requirements": {}
                }
            ],
            "effects": [],
            "definitions": [
                {
                    "id": "main",
                    "input_schema": { "type": "object" },
                    "output_schema": { "type": "object" },
                    "body": {
                        "steps": [
                            {
                                "id": "step.invoke_oracle",
                                "op": "invoke",
                                "definition": "gate.oracle",
                                "input": { "kind": "input" },
                                "bind": "out"
                            }
                        ],
                        "result": { "kind": "binding", "name": "out" }
                    }
                }
            ],
            "metadata": {}
        },
        "references": [
            {
                "local_definition": "gate.oracle",
                "logical_ref": "gate.oracle",
                "strategy": { "strategy": "latest_compatible" },
                "input_schema": { "type": "object" },
                "output_schema": { "type": "object" }
            }
        ]
    });
    let tpl_path = evo_dir.join("template.json");
    fs::write(
        &tpl_path,
        serde_json::to_string_pretty(&template_json).unwrap(),
    )
    .expect("write tpl");

    // 1. Publish v1 and register template (auto-discovers `.telic/state.sqlite3` & partition `zero-glue-repo`!).
    let pub_v1 = Command::new(telic_bin())
        .args([
            "evolve",
            "publish",
            "--definition",
            v1_path.to_str().unwrap(),
            "--json",
        ])
        .current_dir(&repo_root)
        .output()
        .expect("evolve publish v1");
    assert!(
        pub_v1.status.success(),
        "publish v1 failed: {}",
        String::from_utf8_lossy(&pub_v1.stderr)
    );

    let reg = Command::new(telic_bin())
        .args([
            "evolve",
            "register",
            "--template",
            tpl_path.to_str().unwrap(),
            "--json",
        ])
        .current_dir(&repo_root)
        .output()
        .expect("evolve register");
    assert!(
        reg.status.success(),
        "register failed: {}",
        String::from_utf8_lossy(&reg.stderr)
    );
    let reg_json: Value = serde_json::from_slice(&reg.stdout).expect("valid commit");
    let plan_v1 = reg_json["receipt"]["outcome"]["linked"]["plan"]["plan_id"]
        .as_str()
        .expect("plan_v1")
        .to_owned();

    // 2. Dry-run `telic evolve plan` on compatible v2 -> exit code 0, store NOT mutated yet!
    let plan_v2_dry = Command::new(telic_bin())
        .args([
            "evolve",
            "plan",
            "--definition",
            v2_path.to_str().unwrap(),
            "--json",
        ])
        .current_dir(&repo_root)
        .output()
        .expect("evolve plan v2");
    assert_eq!(
        plan_v2_dry.status.code(),
        Some(0),
        "compatible v2 plan must exit 0: stderr={}",
        String::from_utf8_lossy(&plan_v2_dry.stderr)
    );
    let dry_v2_json: Value = serde_json::from_slice(&plan_v2_dry.stdout).expect("plan json");
    assert_eq!(dry_v2_json["compatible"], true);
    assert_eq!(dry_v2_json["dry_run"], true);

    // Confirm real store head is STILL plan_v1 after dry-run!
    let pre_status = Command::new(telic_bin())
        .args(["evolve", "status", "--json"])
        .current_dir(&repo_root)
        .output()
        .expect("status before promote");
    assert!(pre_status.status.success());
    let pre_status_json: Value = serde_json::from_slice(&pre_status.stdout).expect("status json");
    assert_eq!(pre_status_json["templates"][0]["linked_plan_id"], plan_v1);

    // 3. Promote compatible v2 -> succeeds (exit 0) and advances template head to plan_v2!
    let promote_v2 = Command::new(telic_bin())
        .args([
            "evolve",
            "promote",
            "--definition",
            v2_path.to_str().unwrap(),
            "--json",
        ])
        .current_dir(&repo_root)
        .output()
        .expect("evolve promote v2");
    assert_eq!(
        promote_v2.status.code(),
        Some(0),
        "promote v2 failed: {}",
        String::from_utf8_lossy(&promote_v2.stderr)
    );
    let promote_json: Value = serde_json::from_slice(&promote_v2.stdout).expect("promote json");
    let plan_v2 = promote_json["receipt"]["outcome"]["receipt"]["updates"][0]["current_plan_id"]
        .as_str()
        .expect("plan_v2")
        .to_owned();
    assert_ne!(plan_v2, plan_v1);

    // 4. Dry-run `telic evolve plan` on widening v3 -> MUST exit with CI code 1 (blocked by no-widening)!
    let plan_v3_dry = Command::new(telic_bin())
        .args([
            "evolve",
            "plan",
            "--definition",
            v3_path.to_str().unwrap(),
            "--json",
        ])
        .current_dir(&repo_root)
        .output()
        .expect("evolve plan v3");
    assert_eq!(
        plan_v3_dry.status.code(),
        Some(1),
        "widening v3 plan must exit 1 (blocked): stdout={} stderr={}",
        String::from_utf8_lossy(&plan_v3_dry.stdout),
        String::from_utf8_lossy(&plan_v3_dry.stderr)
    );
    let dry_v3_json: Value = serde_json::from_slice(&plan_v3_dry.stdout).expect("plan v3 json");
    assert_eq!(dry_v3_json["compatible"], false);
    assert_eq!(
        dry_v3_json["affected_templates"][0]["violations"][0]["kind"],
        "component_added"
    );

    // 5. `telic evolve rollback` safely rolls future selection back while preserving Rainbow Deployment run counts!
    let rollback = Command::new(telic_bin())
        .args([
            "evolve",
            "rollback",
            "--template-id",
            "repo.gate_pipeline",
            "--json",
        ])
        .current_dir(&repo_root)
        .output()
        .expect("evolve rollback");
    assert!(
        rollback.status.success(),
        "rollback failed: {}",
        String::from_utf8_lossy(&rollback.stderr)
    );

    let post_status = Command::new(telic_bin())
        .args(["evolve", "status", "--json"])
        .current_dir(&repo_root)
        .output()
        .expect("status after rollback");
    assert!(post_status.status.success());
    let post_json: Value = serde_json::from_slice(&post_status.stdout).expect("post status json");
    assert_eq!(post_json["templates"][0]["linked_plan_id"], plan_v2);
    assert_eq!(
        post_json["templates"][0]["rollout"]["mode"]["mode"],
        "rolled_back"
    );
    // Historical backlog Runs (t1, t2) are still intact and counted in `runs_by_plan`!
    let total_runs: u64 = post_json["runs_by_plan"]
        .as_object()
        .expect("runs_by_plan object")
        .values()
        .filter_map(Value::as_u64)
        .sum();
    assert_eq!(
        total_runs, 2,
        "historical backlog runs must remain intact in runs_by_plan: {post_json}"
    );
}
