//! Integration tests for human-first CLI commands: `help`, `demo`, `init`, and `inspect`.

use std::process::Command;

use serde_json::Value;
use tempfile::tempdir;

fn telic_bin() -> &'static str {
    env!("CARGO_BIN_EXE_telic")
}

#[test]
fn help_exits_zero_and_lists_getting_started_commands() {
    for arg in ["--help", "-h", "help"] {
        let out = Command::new(telic_bin()).arg(arg).output().expect("run help");
        assert!(out.status.success(), "help arg {arg} failed: {out:?}");
        let stdout = String::from_utf8(out.stdout).expect("utf8");
        assert!(stdout.contains("GETTING STARTED"));
        assert!(stdout.contains("telic demo"));
        assert!(stdout.contains("telic init"));
        assert!(stdout.contains("telic inspect"));
    }
}

#[test]
fn demo_crash_reconcile_and_convergence_succeed_in_human_and_json_modes() {
    let human = Command::new(telic_bin())
        .arg("demo")
        .output()
        .expect("run demo");
    assert!(human.status.success(), "demo failed: {human:?}");
    let stdout = String::from_utf8(human.stdout).expect("utf8");
    assert!(stdout.contains("Charges applied: 1"));
    assert!(stdout.contains("Reconciliations: 1"));

    let json_out = Command::new(telic_bin())
        .args(["demo", "crash-reconcile", "--json"])
        .output()
        .expect("run demo json");
    assert!(json_out.status.success(), "demo json failed: {json_out:?}");
    let parsed: Value = serde_json::from_slice(&json_out.stdout).expect("valid json");
    assert_eq!(parsed["scenario"], "crash-reconcile");
    assert_eq!(parsed["outcome"], "completed");
    assert_eq!(parsed["provider_charges"], 1);
    assert_eq!(parsed["reconciliations"], 1);

    let conv = Command::new(telic_bin())
        .args(["demo", "convergence", "--json"])
        .output()
        .expect("run demo convergence");
    assert!(conv.status.success(), "demo convergence failed: {conv:?}");
    let conv_json: Value = serde_json::from_slice(&conv.stdout).expect("valid json");
    assert_eq!(conv_json["outcome"], "completed");
    assert!(conv_json["attempts"].as_u64().unwrap_or(0) >= 1);
}

#[test]
fn init_scaffolds_runnable_yaml_and_language_templates_with_overwrite_guard() {
    let dir = tempdir().expect("tempdir");
    let yaml_dir = dir.path().join("yaml-starter");

    let init = Command::new(telic_bin())
        .args(["init", yaml_dir.to_str().unwrap()])
        .output()
        .expect("run init");
    assert!(init.status.success(), "init failed: {init:?}");
    let manifest_path = yaml_dir.join("telic.yaml");
    assert!(manifest_path.exists());

    // Second init without --force must refuse to overwrite.
    let second = Command::new(telic_bin())
        .args(["init", yaml_dir.to_str().unwrap()])
        .output()
        .expect("second init");
    assert!(!second.status.success());

    // Running `telic apply` on the generated starter works out of the box from any cwd!
    let apply = Command::new(telic_bin())
        .current_dir(dir.path())
        .args(["apply", manifest_path.to_str().unwrap()])
        .output()
        .expect("apply starter");
    assert!(
        apply.status.success(),
        "apply starter failed: {}",
        String::from_utf8_lossy(&apply.stderr)
    );
    let report: Value = serde_json::from_slice(&apply.stdout).expect("valid apply json");
    assert_eq!(report["outcome"], "completed");

    // Language templates scaffold cleanly too.
    for (tpl, expected_file) in [
        ("typescript", "flow.mjs"),
        ("python", "flow.py"),
        ("go", "main.go"),
        ("rust", "main.rs"),
    ] {
        let sub = dir.path().join(format!("tpl-{tpl}"));
        let out = Command::new(telic_bin())
            .args(["init", sub.to_str().unwrap(), "--template", tpl])
            .output()
            .expect("init language");
        assert!(out.status.success(), "init {tpl} failed: {out:?}");
        assert!(sub.join(expected_file).exists());
    }
}

#[test]
fn inspect_reads_persisted_sqlite_durable_run() {
    let dir = tempdir().expect("tempdir");
    let store_path = dir.path().join("state.sqlite3");
    let manifest_path = dir.path().join("durable.yaml");

    // Generate starter YAML and switch policy mode to durable sqlite.
    let init = Command::new(telic_bin())
        .args(["init", dir.path().to_str().unwrap()])
        .output()
        .expect("init");
    assert!(init.status.success());
    let yaml = std::fs::read_to_string(dir.path().join("telic.yaml")).expect("read yaml");
    let durable_yaml = yaml.replace(
        "mode: embedded",
        &format!("mode: durable\n  store: \"sqlite:{}\"", store_path.display()),
    );
    std::fs::write(&manifest_path, durable_yaml).expect("write durable yaml");

    let apply = Command::new(telic_bin())
        .args([
            "apply",
            manifest_path.to_str().unwrap(),
            "--run-id",
            "run:inspect-test",
        ])
        .output()
        .expect("apply durable");
    assert!(
        apply.status.success(),
        "apply durable failed: {}",
        String::from_utf8_lossy(&apply.stderr)
    );

    let list = Command::new(telic_bin())
        .args([
            "inspect",
            "--store",
            "sqlite",
            "--path",
            store_path.to_str().unwrap(),
        ])
        .output()
        .expect("inspect list");
    assert!(
        list.status.success(),
        "inspect list failed: {}",
        String::from_utf8_lossy(&list.stderr)
    );
    let list_stdout = String::from_utf8(list.stdout).expect("utf8");
    assert!(list_stdout.contains("run:inspect-test"));

    let detail = Command::new(telic_bin())
        .args([
            "inspect",
            "--store",
            "sqlite",
            "--path",
            store_path.to_str().unwrap(),
            "--run",
            "run:inspect-test",
            "--json",
        ])
        .output()
        .expect("inspect detail");
    assert!(
        detail.status.success(),
        "inspect detail failed: {}",
        String::from_utf8_lossy(&detail.stderr)
    );
    let parsed: Value = serde_json::from_slice(&detail.stdout).expect("valid inspect json");
    assert_eq!(parsed["run"]["run_id"], "run:inspect-test");
}
