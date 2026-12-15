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
        let out = Command::new(telic_bin())
            .arg(arg)
            .output()
            .expect("run help");
        assert!(out.status.success(), "help arg {arg} failed: {out:?}");
        let stdout = String::from_utf8(out.stdout).expect("utf8");
        assert!(stdout.contains("GETTING STARTED"));
        assert!(stdout.contains("telic demo"));
        assert!(stdout.contains("evolution"));
        assert!(stdout.contains("scale"));
        assert!(stdout.contains("convergence"));
        assert!(stdout.contains("telic init"));
        assert!(stdout.contains("telic inspect"));
    }
}

#[test]
fn demo_runs_evolution_scale_convergence_and_effects_in_human_and_json_modes() {
    // Default demo is `evolution`.
    let default_human = Command::new(telic_bin())
        .arg("demo")
        .output()
        .expect("run default demo");
    assert!(
        default_human.status.success(),
        "default demo failed: {}",
        String::from_utf8_lossy(&default_human.stderr)
    );
    let evo_text = String::from_utf8(default_human.stdout).expect("utf8");
    assert!(evo_text.contains("live evolution"));
    assert!(evo_text.contains("BLOCKED"));

    let evo_json = Command::new(telic_bin())
        .args(["demo", "evolution", "--json"])
        .output()
        .expect("run demo evolution json");
    assert!(evo_json.status.success(), "demo evolution json failed");
    let evo: Value = serde_json::from_slice(&evo_json.stdout).expect("valid evo json");
    assert_eq!(evo["scenario"], "evolution");
    assert_eq!(evo["compatible_relinked"], true);
    assert_eq!(evo["incompatible_blocked"], true);
    assert_eq!(evo["active_head_plan_id"], evo["plan_v2_id"]);

    // Scale demo (100,000 virtual items, bounded frontier=8, weighted fairness).
    let scale_json = Command::new(telic_bin())
        .args(["demo", "scale", "--json"])
        .output()
        .expect("run demo scale json");
    assert!(
        scale_json.status.success(),
        "demo scale failed: {}",
        String::from_utf8_lossy(&scale_json.stderr)
    );
    let scale: Value = serde_json::from_slice(&scale_json.stdout).expect("valid scale json");
    assert_eq!(scale["scenario"], "scale");
    assert_eq!(scale["logical_backlog"], 100_000);
    assert_eq!(scale["frontier_limit"], 8);
    assert_eq!(scale["fairness_preserved"], true);

    // Convergence demo (independent calibrated oracle).
    let conv_json = Command::new(telic_bin())
        .args(["demo", "convergence", "--json"])
        .output()
        .expect("run demo convergence");
    assert!(conv_json.status.success(), "demo convergence failed");
    let conv: Value = serde_json::from_slice(&conv_json.stdout).expect("valid conv json");
    assert_eq!(conv["outcome"], "completed");
    assert!(conv["attempts"].as_u64().unwrap_or(0) >= 1);

    // Effects demo (plus backward-compatible `crash-reconcile` alias).
    for name in ["effects", "crash-reconcile"] {
        let eff_json = Command::new(telic_bin())
            .args(["demo", name, "--json"])
            .output()
            .expect("run demo effects");
        assert!(eff_json.status.success(), "demo {name} failed");
        let eff: Value = serde_json::from_slice(&eff_json.stdout).expect("valid eff json");
        assert_eq!(eff["scenario"], "effects");
        assert_eq!(eff["provider_charges"], 1);
        assert_eq!(eff["reconciliations"], 1);
    }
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

    let second = Command::new(telic_bin())
        .args(["init", yaml_dir.to_str().unwrap()])
        .output()
        .expect("second init");
    assert!(!second.status.success());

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

    let init = Command::new(telic_bin())
        .args(["init", dir.path().to_str().unwrap()])
        .output()
        .expect("init");
    assert!(init.status.success());
    let yaml = std::fs::read_to_string(dir.path().join("telic.yaml")).expect("read yaml");
    let durable_yaml = yaml.replace(
        "mode: embedded",
        &format!(
            "mode: durable\n  store: \"sqlite:{}\"",
            store_path.display()
        ),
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
    assert!(list.status.success());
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
    assert!(detail.status.success());
    let parsed: Value = serde_json::from_slice(&detail.stdout).expect("valid inspect json");
    assert_eq!(parsed["run"]["run_id"], "run:inspect-test");
    assert!(
        parsed["artifacts"].is_object(),
        "inspect --json should include dereferenced artifacts map by default"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn unconverged_durable_apply_surfaces_verdict_diagnostics_in_report_stderr_and_inspect() {
    let dir = tempdir().expect("tempdir");
    let store_path = dir.path().join("unconverged.sqlite3");
    let manifest_path = dir.path().join("unconverged.yaml");

    let init = Command::new(telic_bin())
        .args(["init", dir.path().to_str().unwrap()])
        .output()
        .expect("init");
    assert!(init.status.success());

    let yaml = std::fs::read_to_string(dir.path().join("telic.yaml")).expect("read yaml");
    // Limit convergence to 1 attempt so Attempt 1's buggy proposal fails to converge.
    let unconverged_yaml = yaml.replace("max_attempts: 4", "max_attempts: 1").replace(
        "mode: embedded",
        &format!(
            "mode: durable\n  store: \"sqlite:{}\"",
            store_path.display()
        ),
    );
    std::fs::write(&manifest_path, unconverged_yaml).expect("write unconverged yaml");

    let apply = Command::new(telic_bin())
        .args([
            "apply",
            manifest_path.to_str().unwrap(),
            "--run-id",
            "run:unconverged-cli",
        ])
        .output()
        .expect("apply unconverged");
    assert!(
        !apply.status.success(),
        "unconverged apply must exit non-zero"
    );

    let report: Value = serde_json::from_slice(&apply.stdout).expect("valid ApplyReport JSON");
    assert_eq!(report["outcome"], "failed");
    assert_eq!(report["diagnostic_artifact"]["status"], "violated");
    assert!(
        report["diagnostic_artifact"]["fingerprint"]["law"]
            .as_str()
            .is_some()
    );
    assert!(
        report["diagnostic_artifact"]
            .get("counterexample")
            .is_some()
    );

    let stderr = String::from_utf8(apply.stderr).expect("utf8 stderr");
    assert!(
        stderr.contains("[law=") && stderr.contains("counterexample="),
        "expected stderr to surface verdict fingerprint and counterexample, got: {stderr}"
    );

    // 1. Inspect in JSON mode: verify full CriterionVerdict payload is dereferenced.
    let inspect_json = Command::new(telic_bin())
        .args([
            "inspect",
            "--store",
            "sqlite",
            "--path",
            store_path.to_str().unwrap(),
            "--run",
            "run:unconverged-cli",
            "--json",
        ])
        .output()
        .expect("inspect unconverged json");
    assert!(
        inspect_json.status.success(),
        "inspect json failed: {}",
        String::from_utf8_lossy(&inspect_json.stderr)
    );
    let inspected: Value =
        serde_json::from_slice(&inspect_json.stdout).expect("valid inspect json");
    assert_eq!(inspected["diagnostic_artifact"]["status"], "violated");
    assert_eq!(
        inspected["diagnostic_artifact"],
        report["diagnostic_artifact"]
    );
    assert_eq!(
        inspected["run"]["execution_status"]["failure"]["detail"]["payload"],
        report["diagnostic_artifact"]
    );
    let occs = inspected["occurrences"]
        .as_array()
        .expect("occurrences array");
    assert!(!occs.is_empty());
    assert!(
        occs.iter()
            .any(|o| o["outcome"]["output"].get("payload").is_some()),
        "occurrence outcomes must include dereferenced payload: {occs:?}"
    );

    // 2. Inspect in human mode: verify Diagnostic and payload lines appear clearly.
    let inspect_human = Command::new(telic_bin())
        .args([
            "inspect",
            "--store",
            "sqlite",
            "--path",
            store_path.to_str().unwrap(),
            "--run",
            "run:unconverged-cli",
        ])
        .output()
        .expect("inspect unconverged human");
    assert!(inspect_human.status.success());
    let human_stdout = String::from_utf8(inspect_human.stdout).expect("utf8");
    assert!(
        human_stdout.contains("Diagnostic:") && human_stdout.contains("\"status\":\"violated\""),
        "human inspect must display dereferenced verdict diagnostic: {human_stdout}"
    );
    assert!(
        human_stdout.contains("payload:"),
        "human inspect must display occurrence payload: {human_stdout}"
    );

    // 3. `--no-dereference` cleanly omits dereferenced payloads when raw refs are requested.
    let inspect_raw = Command::new(telic_bin())
        .args([
            "inspect",
            "--store",
            "sqlite",
            "--path",
            store_path.to_str().unwrap(),
            "--run",
            "run:unconverged-cli",
            "--no-dereference",
            "--json",
        ])
        .output()
        .expect("inspect raw json");
    assert!(inspect_raw.status.success());
    let raw_parsed: Value = serde_json::from_slice(&inspect_raw.stdout).expect("valid raw json");
    assert!(raw_parsed.get("artifacts").is_none());
    assert!(raw_parsed.get("diagnostic_artifact").is_none());
    assert!(
        raw_parsed["run"]["execution_status"]["failure"]["detail"]
            .get("payload")
            .is_none()
    );
}
