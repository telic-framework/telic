//! Tests for 4-state command-level mutation calibration (`telic-oracle`).

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

use serde_json::json;
use telic_oracle::{
    CommandCalibrationConfig, CommandCalibrationReport, OraclePlugin, run_command_calibration,
};
use telic_runtime::{PluginHost, PluginRequest, PluginResponse};
use tempfile::tempdir;

fn init_git_repo(dir: &Path, lib_content: &str, verify_sh: &str) {
    let run = |args: &[&str]| {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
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
    fs::write(dir.join("lib.txt"), lib_content).expect("write lib.txt");
    fs::write(dir.join("verify.sh"), verify_sh).expect("write verify.sh");
    run(&["add", "lib.txt", "verify.sh"]);
    run(&["commit", "-m", "initial"]);
}

#[test]
fn baseline_failure_blocks_immediately_without_marking_mutants_killed() {
    let dir = tempdir().expect("tempdir");
    init_git_repo(
        dir.path(),
        "value=0\n",
        "#!/bin/sh\nset -eu\ngrep -q '^value=42$' lib.txt\n",
    );

    let mutants_path = dir.path().join("mutants.yaml");
    fs::write(
        &mutants_path,
        r#"
gate_command: ["sh", "./verify.sh"]
mutants:
  - id: mutant.break_value
    replace:
      file: lib.txt
      find: "value=0"
      replace: "value=99"
"#,
    )
    .expect("write mutants.yaml");

    let cfg = CommandCalibrationConfig {
        repo_root: Some(dir.path().to_path_buf()),
        mutants_file: Some(mutants_path),
        ..CommandCalibrationConfig::default()
    };

    let err = run_command_calibration(
        &cfg,
        &json!({ "calibration_mutants": ["mutant.break_value"] }),
    )
    .expect_err("broken baseline must fail closed");
    assert!(
        err.to_string().contains("baseline_failed"),
        "expected baseline_failed error, got: {err}"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn four_state_classification_handles_killed_survived_unviable_and_timed_out() {
    let dir = tempdir().expect("tempdir");
    init_git_repo(
        dir.path(),
        "value=42\n# comment line\ndup=1\ndup=1\n",
        r"#!/bin/sh
set -eu
if [ -f forbidden.secret ]; then
  echo 'forbidden file detected' >&2
  exit 1
fi
if grep -q '^hang=1$' lib.txt; then
  sleep 30
fi
grep -q '^value=42$' lib.txt
",
    );

    let mutants_path = dir.path().join("mutants.yaml");
    fs::write(
        &mutants_path,
        r##"
gate_command: ["sh", "./verify.sh"]
timeout_multiplier: 2.0
min_timeout_ms: 400
mutants:
  - id: mutant.replace_value
    description: Break value=42 invariant via single-match replace
    replace:
      file: lib.txt
      find: "value=42"
      replace: "value=0"
  - id: mutant.patch_value
    description: Break value=42 invariant via unified diff literal block scalar
    patch: |
      --- a/lib.txt
      +++ b/lib.txt
      @@ -1,4 +1,4 @@
      -value=42
      +value=7
       # comment line
       dup=1
       dup=1
  - id: mutant.forbidden_file
    description: Inject forbidden tracked file via write_file
    write_file:
      file: forbidden.secret
      content: "leak\n"
  - id: mutant.comment_only_survivor
    description: Comment change is NOT caught by gate and must be classified survived
    replace:
      file: lib.txt
      find: "# comment line"
      replace: "# mutated comment"
  - id: mutant.unviable_ambiguous
    description: Non-unique match must be classified unviable, NEVER killed
    replace:
      file: lib.txt
      find: "dup=1"
      replace: "dup=2"
  - id: mutant.unviable_bad_patch
    description: Non-applying patch must be classified unviable, NEVER killed
    patch: |
      --- a/lib.txt
      +++ b/lib.txt
      @@ -1,1 +1,1 @@
      -nonexistent_line
      +replaced
  - id: mutant.infinite_hang
    description: Gate hang must be terminated cleanly and classified timed_out
    replace:
      file: lib.txt
      find: "# comment line"
      replace: "hang=1"
"##,
    )
    .expect("write mutants.yaml");

    let cfg = CommandCalibrationConfig {
        repo_root: Some(dir.path().to_path_buf()),
        mutants_file: Some(mutants_path),
        ..CommandCalibrationConfig::default()
    };

    let started = Instant::now();
    let report = run_command_calibration(
        &cfg,
        &json!({
            "calibration_mutants": [
                "mutant.replace_value",
                "mutant.patch_value",
                "mutant.forbidden_file",
                "mutant.comment_only_survivor",
                "mutant.unviable_ambiguous",
                "mutant.unviable_bad_patch",
                "mutant.missing_from_catalog",
                "mutant.infinite_hang"
            ]
        }),
    )
    .expect("calibration returns structured 4-state report");
    let elapsed = started.elapsed();

    assert_eq!(
        report.killed,
        vec![
            "mutant.replace_value",
            "mutant.patch_value",
            "mutant.forbidden_file"
        ]
    );
    assert_eq!(report.survived, vec!["mutant.comment_only_survivor"]);
    assert_eq!(
        report.unviable,
        vec![
            "mutant.unviable_ambiguous",
            "mutant.unviable_bad_patch",
            "mutant.missing_from_catalog"
        ]
    );
    assert_eq!(report.timed_out, vec!["mutant.infinite_hang"]);
    assert!(
        !report.passed(),
        "survived + unviable must fail report.passed()"
    );
    assert!(
        elapsed.as_secs() < 10,
        "timed_out mutant must be terminated promptly, took {elapsed:?}"
    );

    // Ensure main repo was never mutated by any sandbox run.
    let lib_after = fs::read_to_string(dir.path().join("lib.txt")).expect("read lib.txt");
    assert!(lib_after.starts_with("value=42\n"));
    assert!(!dir.path().join("forbidden.secret").exists());
}

#[test]
fn oracle_plugin_serves_command_calibration_and_default_gate_command() {
    let dir = tempdir().expect("tempdir");
    init_git_repo(
        dir.path(),
        "value=42\n",
        "#!/bin/sh\nset -eu\ngrep -q '^value=42$' lib.txt\n",
    );

    let mutants_path = dir.path().join("mutants.json");
    fs::write(
        &mutants_path,
        r#"{
            "mutants": [
                {
                    "id": "mutant.zero_value",
                    "replace": { "file": "lib.txt", "find": "value=42", "replace": "value=0" }
                }
            ]
        }"#,
    )
    .expect("write mutants.json");

    let mut plugin = OraclePlugin::with_command_calibration(
        "telic.plugin.command-oracle",
        "command-oracle-v1",
        CommandCalibrationConfig {
            gate_command: vec!["sh".to_owned(), "./verify.sh".to_owned()],
            repo_root: Some(dir.path().to_path_buf()),
            mutants_file: Some(mutants_path),
            timeout_multiplier: Some(5.0),
            min_timeout_ms: Some(5_000),
        },
    );

    // 1. `oracle.calibrate` runs 4-state calibration and kills the mutant.
    let cal_resp = plugin
        .invoke(PluginRequest::Call {
            component: "oracle.calibrate".to_owned(),
            input: json!({
                "calibration_mutants": ["mutant.zero_value"]
            }),
        })
        .expect("oracle.calibrate succeeds");
    let PluginResponse::CallResult { value } = cal_resp else {
        panic!("expected CallResult, got {cal_resp:?}");
    };
    let report: CommandCalibrationReport =
        serde_json::from_value(value).expect("valid CommandCalibrationReport");
    assert!(report.passed());
    assert_eq!(report.killed, vec!["mutant.zero_value"]);
    assert!(report.survived.is_empty());
    assert!(report.unviable.is_empty());

    // 2. `oracle.verify_command` defaults `command` from configured `gate_command` and accepts `scope_envelope`.
    let verify_resp = plugin
        .invoke(PluginRequest::Call {
            component: "oracle.verify_command".to_owned(),
            input: json!({
                "check_id": "repo.gate",
                "scope_envelope": {
                    "input": {},
                    "candidate": { "worktree_path": dir.path().display().to_string() },
                    "attempt": 1
                }
            }),
        })
        .expect("oracle.verify_command succeeds");
    let PluginResponse::CallResult { value: verdict } = verify_resp else {
        panic!("expected CallResult");
    };
    assert_eq!(verdict["status"], json!("satisfied"));
}
