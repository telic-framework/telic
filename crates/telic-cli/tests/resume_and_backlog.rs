//! Integration tests for `telic resume` and durable `SQLite` `telic backlog` / `telic apply --backlog`.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use serde_json::{Value, json};
use telic_durable::{
    DURABLE_CONTROL_VERSION, DurableCommand, DurableResponse, DurableStoreControl,
    MAX_DURABLE_QUERY_PAGE_BYTES, MAX_DURABLE_QUERY_PAGE_ITEMS,
};
use telic_durable_protocol::WaitActivationSource;
use telic_store_sqlite::SqliteStore;
use tempfile::tempdir;

fn telic_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_telic"))
}

#[test]
#[allow(clippy::too_many_lines)]
fn resume_handles_completed_waiting_and_activated_ready_runs() {
    let dir = tempdir().expect("tempdir");
    let root = fs::canonicalize(dir.path()).expect("canon");
    let store_path = root.join(".telic/state.sqlite3");
    let packages_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packages");

    // 1. Starter convergence manifest -> durable `telic apply` completes -> `telic resume` reports Completed without re-running.
    let init = Command::new(telic_bin())
        .args(["init", root.to_str().unwrap()])
        .output()
        .expect("init");
    assert!(init.status.success());

    let apply = Command::new(telic_bin())
        .args([
            "apply",
            root.join("telic.yaml").to_str().unwrap(),
            "--store",
            &format!("sqlite:{}", store_path.display()),
            "--run-id",
            "run:already-done",
        ])
        .output()
        .expect("apply");
    assert!(
        apply.status.success(),
        "apply failed: {}",
        String::from_utf8_lossy(&apply.stderr)
    );

    let resume_done = Command::new(telic_bin())
        .args([
            "resume",
            "--run",
            "run:already-done",
            "--store",
            &format!("sqlite:{}", store_path.display()),
            "--json",
        ])
        .output()
        .expect("resume completed");
    assert!(
        resume_done.status.success(),
        "resume completed failed: {}",
        String::from_utf8_lossy(&resume_done.stderr)
    );
    let done_json: Value = serde_json::from_slice(&resume_done.stdout).expect("valid json");
    assert_eq!(done_json["status"], "completed");
    assert_eq!(done_json["re_executed"], false);

    // 2. Manifest with a Wait step -> parks in Waiting -> `telic resume` reports parked wait cleanly ->
    //    after activating the wait, `telic resume` claims via co-located SqliteClock and completes!
    let wait_manifest = root.join("wait-flow.yaml");
    fs::write(
        &wait_manifest,
        r#"manifest_version: "telic.manifest/1"
name: test.wait-resume
imports:
  - "telic/oracle@1"
flow:
  entry: main
  definitions:
    - id: main
      body:
        steps:
          - id: wait_approval
            op: wait
            wait:
              kind: signal
              key: "ticket-1"
              consume_once: true
            bind: approval
        result: $approval
bindings:
  providers:
    - provider_id: oracle-runner
      implementation_id: telic.plugin.oracle-runner
      revision: oracle-runner-v1
      builtin: oracle
      components: [oracle.verify]
policy:
  mode: durable
"#,
    )
    .expect("write wait-flow.yaml");

    let park = Command::new(telic_bin())
        .args([
            "apply",
            wait_manifest.to_str().unwrap(),
            "--package-dir",
            packages_dir.to_str().unwrap(),
            "--store",
            &format!("sqlite:{}", store_path.display()),
            "--run-id",
            "run:parked-wait",
        ])
        .output()
        .expect("apply parked");
    // `apply` exits non-zero because Suspended is non-terminal, which is expected.
    assert!(!park.status.success());
    let park_report: Value = serde_json::from_slice(&park.stdout).unwrap_or_else(|e| {
        panic!(
            "expected ApplyReport JSON on stdout (err={e}): stderr={}",
            String::from_utf8_lossy(&park.stderr)
        )
    });
    assert!(
        park_report["error"]
            .as_str()
            .is_some_and(|s| s.contains("Suspended")),
        "expected Suspended boundary, got: {park_report}"
    );

    let waiting = Command::new(telic_bin())
        .args([
            "resume",
            "--run",
            "run:parked-wait",
            "--store",
            &format!("sqlite:{}", store_path.display()),
            "--json",
        ])
        .output()
        .expect("resume waiting");
    assert!(
        waiting.status.success(),
        "resume waiting failed: {}",
        String::from_utf8_lossy(&waiting.stderr)
    );
    let wait_json: Value = serde_json::from_slice(&waiting.stdout).expect("valid json");
    assert_eq!(wait_json["status"], "waiting");
    assert_eq!(wait_json["re_executed"], false);
    let wait_id = wait_json["parked_waits"][0]["wait_id"]
        .as_str()
        .expect("parked wait_id")
        .to_owned();

    // Activate the parked signal wait durably in SQLite -> transitions run to Ready.
    let store =
        SqliteStore::open(&store_path, telic_manifest::MANIFEST_STORE_DOMAIN).expect("open store");
    let mut ctrl = DurableStoreControl::open(store).expect("open control");
    let waits_page = ctrl
        .submit(DurableCommand::RunWaitPage {
            control_version: DURABLE_CONTROL_VERSION.to_owned(),
            run_id: "run:parked-wait".to_owned(),
            expected_revision: None,
            cursor: None,
            limit: MAX_DURABLE_QUERY_PAGE_ITEMS,
            max_canonical_bytes: MAX_DURABLE_QUERY_PAGE_BYTES,
        })
        .expect("wait page");
    let DurableResponse::RunWaitPage { page, .. } = waits_page else {
        panic!("expected wait page");
    };
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].wait_id, wait_id);

    ctrl.submit(DurableCommand::ActivateWait {
        control_version: DURABLE_CONTROL_VERSION.to_owned(),
        activation_id: "act:approval-1".to_owned(),
        source: WaitActivationSource::Signal {
            key: "ticket-1".to_owned(),
        },
        wait_ids: BTreeSet::from([wait_id]),
        value: json!({ "approved_by": "ops" }),
    })
    .expect("activate wait");
    drop(ctrl);

    // Now `telic resume` drives Ready -> Completed!
    let resumed = Command::new(telic_bin())
        .args([
            "resume",
            "--run",
            "run:parked-wait",
            wait_manifest.to_str().unwrap(),
            "--package-dir",
            packages_dir.to_str().unwrap(),
            "--store",
            &format!("sqlite:{}", store_path.display()),
            "--json",
        ])
        .output()
        .expect("resume ready");
    assert!(
        resumed.status.success(),
        "resume ready failed: stdout={} stderr={}",
        String::from_utf8_lossy(&resumed.stdout),
        String::from_utf8_lossy(&resumed.stderr)
    );
    let resumed_json: Value = serde_json::from_slice(&resumed.stdout).expect("valid json");
    assert_eq!(resumed_json["status"], "completed");
    assert_eq!(resumed_json["re_executed"], true);
    assert_eq!(resumed_json["result"], json!({ "approved_by": "ops" }));
}

#[test]
#[allow(clippy::too_many_lines)]
fn durable_backlog_runs_dag_halts_fail_closed_and_resumes_idempotently_from_sqlite() {
    let dir = tempdir().expect("tempdir");
    let root = fs::canonicalize(dir.path()).expect("canon");
    fs::create_dir_all(root.join(".git")).expect("create .git boundary");
    let packages_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packages");

    let init = Command::new(telic_bin())
        .args(["init", root.to_str().unwrap()])
        .output()
        .expect("init");
    assert!(init.status.success());

    let ok_yaml = fs::read_to_string(root.join("telic.yaml")).expect("read starter");
    let fail_yaml = ok_yaml.replace("max_attempts: 4", "max_attempts: 1");
    fs::write(root.join("fail.yaml"), fail_yaml).expect("write fail.yaml");

    let ws_yaml = r#"workspace: backlog-repo
default_workflow: ok
workflows:
  ok:
    manifest: telic.yaml
  failing:
    manifest: fail.yaml
package_dirs:
  - "__PACKAGES__"
state_dir: .telic
"#
    .replace("__PACKAGES__", &packages_dir.display().to_string());
    fs::write(root.join("telic.workspace.yaml"), ws_yaml).expect("write workspace");

    // 1. Backlog where task-b fails -> task-a completes, task-b fails, task-c is NOT run.
    let fail_backlog = root.join("fail-backlog.yaml");
    fs::write(
        &fail_backlog,
        r"
backlog_id: fail-check
tasks:
  - id: task-a
    workflow: ok
  - id: task-b
    workflow: failing
    depends_on: [task-a]
  - id: task-c
    workflow: ok
    depends_on: [task-b]
",
    )
    .expect("write fail backlog");

    let run_fail = Command::new(telic_bin())
        .args(["backlog", "run", "fail-backlog.yaml", "--json"])
        .current_dir(&root)
        .output()
        .expect("backlog run fail");
    assert!(
        !run_fail.status.success(),
        "backlog with failing task must exit non-zero"
    );
    let fail_report: Value = serde_json::from_slice(&run_fail.stdout).expect("valid report json");
    assert_eq!(fail_report["status"], "blocked");
    assert_eq!(fail_report["completed"], 1);
    assert_eq!(fail_report["tasks"][0]["task_id"], "task-a");
    assert_eq!(fail_report["tasks"][0]["status"], "completed");
    assert_eq!(fail_report["tasks"][1]["task_id"], "task-b");
    assert_eq!(fail_report["tasks"][1]["status"], "failed");
    assert_eq!(fail_report["tasks"][2]["task_id"], "task-c");
    assert_eq!(fail_report["tasks"][2]["action"], "skipped_halted");

    // `telic backlog status --json` reads directly from SQLite StateRoot (no external JSON file!).
    let status_out = Command::new(telic_bin())
        .args(["backlog", "status", "fail-backlog.yaml", "--json"])
        .current_dir(&root)
        .output()
        .expect("backlog status");
    assert!(status_out.status.success());
    let status_json: Value = serde_json::from_slice(&status_out.stdout).expect("valid status json");
    assert_eq!(status_json["tasks"][0]["status"], "completed");
    assert_eq!(status_json["tasks"][1]["status"], "failed");
    assert_eq!(status_json["tasks"][2]["status"], "pending");

    // 2. Clean backlog: run task-1 via `telic apply --backlog`, then add task-2 and `telic backlog resume`.
    let grow_backlog = root.join("grow-backlog.yaml");
    fs::write(
        &grow_backlog,
        r"
backlog_id: grow-sprint
tasks:
  - id: task-1
",
    )
    .expect("write phase 1 backlog");

    let first = Command::new(telic_bin())
        .args(["apply", "--backlog", "grow-backlog.yaml", "--json"])
        .current_dir(&root)
        .output()
        .expect("apply --backlog");
    assert!(
        first.status.success(),
        "apply --backlog failed: {}",
        String::from_utf8_lossy(&first.stderr)
    );
    let first_json: Value = serde_json::from_slice(&first.stdout).expect("valid json");
    assert_eq!(first_json["status"], "completed");
    assert_eq!(first_json["executed_now"], 1);
    assert_eq!(first_json["skipped_completed"], 0);

    // Append task-2 depending on task-1 and resume -> skips task-1, executes ONLY task-2!
    fs::write(
        &grow_backlog,
        r"
backlog_id: grow-sprint
tasks:
  - id: task-1
  - id: task-2
    depends_on: [task-1]
",
    )
    .expect("write phase 2 backlog");

    let second = Command::new(telic_bin())
        .args(["backlog", "resume", "grow-backlog.yaml", "--json"])
        .current_dir(&root)
        .output()
        .expect("backlog resume");
    assert!(
        second.status.success(),
        "backlog resume failed: {}",
        String::from_utf8_lossy(&second.stderr)
    );
    let second_json: Value = serde_json::from_slice(&second.stdout).expect("valid json");
    assert_eq!(second_json["status"], "completed");
    assert_eq!(second_json["completed"], 2);
    assert_eq!(second_json["skipped_completed"], 1);
    assert_eq!(second_json["executed_now"], 1);
    assert_eq!(second_json["tasks"][0]["action"], "skipped_completed");
    assert_eq!(second_json["tasks"][1]["action"], "executed");
}
