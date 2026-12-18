//! End-to-end CLI tests for workspace auto-discovery (`apply`, `manifest compile`, `inspect`)
//! and `Scope.criterion` lint warnings.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;
use tempfile::tempdir;

fn telic_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_telic"))
}

#[test]
fn zero_flag_apply_compile_and_inspect_discover_workspace_from_nested_dir() {
    let dir = tempdir().expect("tempdir");
    let root = fs::canonicalize(dir.path()).expect("canon root");
    fs::create_dir_all(root.join(".git")).expect("create .git boundary");
    let telic_dir = root.join("telic");
    fs::create_dir_all(&telic_dir).expect("create telic/");

    // Scaffold a runnable starter YAML inside `telic/` using `telic init`.
    let init = Command::new(telic_bin())
        .args(["init", telic_dir.to_str().unwrap()])
        .output()
        .expect("telic init");
    assert!(
        init.status.success(),
        "init failed: {}",
        String::from_utf8_lossy(&init.stderr)
    );

    let packages_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packages");
    let ws_file = telic_dir.join("workspace.yaml");
    let ws_yaml = r#"workspace: zero-flag-repo
default_workflow: verify
workflows:
  verify:
    manifest: telic/telic.yaml
    kind: convergence
package_dirs:
  - "__PACKAGES__"
state_dir: .telic
"#
    .replace("__PACKAGES__", &packages_dir.display().to_string());
    fs::write(&ws_file, ws_yaml).expect("write telic/workspace.yaml");

    let nested = root.join("crates").join("sub");
    fs::create_dir_all(&nested).expect("create nested dir");

    // 1. `telic manifest compile` with zero manifest/package-dir flags from nested dir.
    let compile = Command::new(telic_bin())
        .args(["manifest", "compile"])
        .current_dir(&nested)
        .output()
        .expect("manifest compile");
    assert!(
        compile.status.success(),
        "compile failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );
    let compiled: Value = serde_json::from_slice(&compile.stdout).expect("valid compile json");
    assert!(compiled["plan_id"].as_str().is_some());

    // 2. `telic apply` with zero manifest/store flags from nested dir.
    let apply = Command::new(telic_bin())
        .args(["apply", "--run-id", "run:ws-zero-flag"])
        .current_dir(&nested)
        .output()
        .expect("apply");
    assert!(
        apply.status.success(),
        "apply failed: {}",
        String::from_utf8_lossy(&apply.stderr)
    );
    let report: Value = serde_json::from_slice(&apply.stdout).expect("valid ApplyReport json");
    assert_eq!(report["outcome"], "completed");
    assert_eq!(report["run_id"], "run:ws-zero-flag");
    assert!(
        root.join(".telic/state.sqlite3").is_file(),
        "state_dir default sqlite store must be created under workspace root"
    );

    // 3. `telic inspect` with zero store/path flags from nested dir.
    let inspect = Command::new(telic_bin())
        .args(["inspect"])
        .current_dir(&nested)
        .output()
        .expect("inspect");
    assert!(
        inspect.status.success(),
        "inspect failed: {}",
        String::from_utf8_lossy(&inspect.stderr)
    );
    let inspect_stdout = String::from_utf8(inspect.stdout).expect("utf8");
    assert!(
        inspect_stdout.contains("Workspace:") && inspect_stdout.contains("workspace.yaml"),
        "expected discovered workspace path in inspect output: {inspect_stdout}"
    );
    assert!(
        inspect_stdout.contains("run:ws-zero-flag"),
        "expected applied run in inspect output: {inspect_stdout}"
    );

    // 4. `telic inspect --json -C <nested>` keeps JSON stdout pure and reports workspace on stderr.
    let inspect_json = Command::new(telic_bin())
        .args(["inspect", "--json", "-C", nested.to_str().unwrap()])
        .output()
        .expect("inspect json");
    assert!(
        inspect_json.status.success(),
        "inspect --json failed: {}",
        String::from_utf8_lossy(&inspect_json.stderr)
    );
    let page: Value = serde_json::from_slice(&inspect_json.stdout).expect("valid inspect json");
    assert!(page["items"].is_array());
    let inspect_stderr = String::from_utf8(inspect_json.stderr).expect("utf8");
    assert!(inspect_stderr.contains("workspace:"));
}

#[test]
fn manifest_compile_warns_on_double_nested_candidate_without_breaking_stdout_json() {
    let dir = tempdir().expect("tempdir");
    let packages_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packages");
    let manifest_path = dir.path().join("warn.yaml");
    fs::write(
        &manifest_path,
        r#"
manifest_version: "telic.manifest/1"
name: test.warn-candidate
imports:
  - "telic/oracle@1"
flow:
  entry: main
  definitions:
    - id: main
      body:
        steps:
          - id: check_scope
            op: scope
            body:
              steps: []
              result: $input
            criterion:
              independent_binding: true
              steps:
                - id: check_cmd
                  op: call
                  component: oracle.verify_command
                  input:
                    command: ["true"]
                    candidate: $input
                  bind: v
              result: $v
            bind: out
        result: $out
"#,
    )
    .expect("write manifest");

    let output = Command::new(telic_bin())
        .args([
            "manifest",
            "compile",
            manifest_path.to_str().unwrap(),
            "--package-dir",
            packages_dir.to_str().unwrap(),
        ])
        .output()
        .expect("compile");
    assert!(
        output.status.success(),
        "compile failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let parsed: Value =
        serde_json::from_slice(&output.stdout).expect("stdout must remain valid JSON");
    assert!(parsed["plan_id"].as_str().is_some());
    let stderr = String::from_utf8(output.stderr).expect("utf8 stderr");
    assert!(
        stderr.contains("scope_envelope: $input") && stderr.contains("check_scope"),
        "expected criterion lint warning on stderr, got: {stderr}"
    );
}
