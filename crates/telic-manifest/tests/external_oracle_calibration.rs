//! Integration tests for external subprocess `oracle.calibrate` routing and strict mutant accounting.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use telic_manifest::{ApplyOptions, ManifestError, apply_manifest, compile_manifest};
use tempfile::tempdir;

const GENERATOR_PY: &str = r#"import json
import os
import sys

req = json.loads(sys.stdin.read())
req_type = req.get("type")

if req_type == "describe":
    resp = {
        "type": "manifest",
        "manifest": {
            "plugin_version": "telic.plugin/1",
            "implementation_id": "ext.python.generator",
            "components": {
                "ext.propose": {"implementation_revision": "ext-gen-v1"}
            },
            "effects": {},
        },
    }
elif req_type == "call" and req.get("component") == "ext.propose":
    marker = os.environ.get("BODY_MARKER_FILE")
    if marker:
        with open(marker, "a", encoding="utf-8") as f:
            f.write("invoked\n")
    inp = req.get("input") or {}
    ctx = inp.get("attempt_ctx") or {}
    attempt = ctx.get("attempt", 1)
    prior = ctx.get("prior_verdicts") or []
    if attempt == 1 and len(prior) == 0:
        candidate = {"candidate_id": "ext-v1-unsafe", "safe": False}
    else:
        candidate = {"candidate_id": "ext-v2-safe", "safe": True}
    resp = {"type": "call_result", "value": candidate}
else:
    resp = {
        "type": "defect",
        "code": "unexpected_request",
        "message": f"unexpected request {req_type!r}",
    }

sys.stdout.write(json.dumps(resp, separators=(",", ":")))
sys.stdout.flush()
"#;

const ORACLE_PY: &str = r#"import json
import os
import sys

req = json.loads(sys.stdin.read())
req_type = req.get("type")

impl_id = os.environ.get("ORACLE_IMPL_ID", "ext.python.oracle")
rev = os.environ.get("ORACLE_DESCRIBE_REVISION", "ext-oracle-v1")
omit_calibrate_op = os.environ.get("ORACLE_OMIT_CALIBRATE_OP", "") == "1"
mode = os.environ.get("ORACLE_CALIBRATE_MODE", "kill_all")
input_log = os.environ.get("ORACLE_CALIBRATE_INPUT_LOG")

if req_type == "describe":
    components = {
        "oracle.verify": {"implementation_revision": rev},
    }
    if not omit_calibrate_op:
        components["oracle.calibrate"] = {"implementation_revision": rev}
    resp = {
        "type": "manifest",
        "manifest": {
            "plugin_version": "telic.plugin/1",
            "implementation_id": impl_id,
            "components": components,
            "effects": {},
        },
    }
elif req_type == "call" and req.get("component") == "oracle.calibrate":
    inp = req.get("input") or {}
    if input_log:
        with open(input_log, "w", encoding="utf-8") as f:
            json.dump(inp, f, sort_keys=True)
    mutants = list(inp.get("calibration_mutants") or [])
    if mode == "kill_all":
        value = {"killed": mutants, "survived": []}
    elif mode == "survive_second":
        value = {"killed": mutants[:1], "survived": mutants[1:]}
    elif mode == "omit_one":
        value = {"killed": mutants[:-1], "survived": []}
    elif mode == "unknown_id":
        value = {"killed": mutants + ["mutant.unknown_extra"], "survived": []}
    elif mode == "dup_across":
        value = {"killed": mutants, "survived": mutants[:1]}
    elif mode == "dup_killed":
        value = {"killed": mutants + mutants[:1], "survived": []}
    elif mode == "extra_field":
        value = {"killed": mutants, "survived": [], "unexpected": True}
    else:
        value = {"killed": [], "survived": mutants}
    resp = {"type": "call_result", "value": value}
elif req_type == "call" and req.get("component") == "oracle.verify":
    inp = req.get("input") or {}
    candidate = inp.get("candidate") if isinstance(inp.get("candidate"), dict) else inp
    if candidate.get("safe") is True:
        verdict = {
            "status": "satisfied",
            "evidence": {
                "reached_states": ["state.ext_init", "state.ext_verified"],
            },
        }
    else:
        verdict = {
            "status": "violated",
            "fingerprint": {
                "law": "law.ext_safety",
                "checkpoint": "check.safe_flag",
                "code": "unsafe_candidate",
            },
            "counterexample": {"safe": False},
        }
    resp = {"type": "call_result", "value": verdict}
else:
    resp = {
        "type": "defect",
        "code": "unexpected_request",
        "message": f"unexpected request {req_type!r}",
    }

sys.stdout.write(json.dumps(resp, separators=(",", ":")))
sys.stdout.flush()
"#;

struct FixtureSpec<'a> {
    generator_script: &'a Path,
    oracle_script: &'a Path,
    marker_file: &'a Path,
    oracle_env: &'a [(&'a str, String)],
    oracle_driver: Option<&'a str>,
    calibration_mutants: &'a [&'a str],
}

#[allow(clippy::too_many_lines)]
fn write_external_manifest(manifest_path: &Path, spec: &FixtureSpec<'_>) {
    let mut oracle_env_lines = String::new();
    for (k, v) in spec.oracle_env {
        let _ = writeln!(oracle_env_lines, "        {k}: {v:?}");
    }
    let oracle_env_block = if oracle_env_lines.is_empty() {
        "      env: {}\n".to_owned()
    } else {
        format!("      env:\n{oracle_env_lines}")
    };

    let driver_line = spec
        .oracle_driver
        .map_or_else(String::new, |d| format!("  oracle_driver: {d:?}\n"));

    let mut mutant_lines = String::new();
    for m in spec.calibration_mutants {
        let _ = writeln!(mutant_lines, "    - {m:?}");
    }

    let yaml = format!(
        r#"manifest_version: "telic.manifest/1"
name: test.external-oracle-calibration
imports: []
flow:
  entry: main
  components:
    - id: ext.propose
      input_schema: {{ type: object }}
      output_schema: {{ type: object }}
      output_artifact_kind: telic.component-output/1
      requirements: {{}}
    - id: oracle.verify
      input_schema: {{ type: object }}
      output_schema: {{ type: object }}
      output_artifact_kind: telic.component-output/1
      requirements: {{}}
    - id: oracle.calibrate
      input_schema: {{ type: object }}
      output_schema: {{ type: object }}
      output_artifact_kind: telic.component-output/1
      requirements: {{}}
  effects: []
  definitions:
    - id: main
      input_schema: {{ type: object }}
      output_schema: {{ type: object }}
      body:
        steps:
          - id: verify_scope
            op: scope
            convergence:
              max_attempts: 3
              context_bind: attempt_ctx
            body:
              steps:
                - id: propose_candidate
                  op: call
                  component: ext.propose
                  input:
                    kind: object
                    fields:
                      attempt_ctx: {{ kind: binding, name: attempt_ctx }}
                  bind: candidate
              result: {{ kind: binding, name: candidate }}
            criterion:
              independent_binding: true
              steps:
                - id: run_oracle
                  op: call
                  component: oracle.verify
                  input: {{ kind: input }}
                  bind: verdict
              result: {{ kind: binding, name: verdict }}
            bind: verified
        result: {{ kind: binding, name: verified }}
bindings:
  providers:
    - provider_id: ext-generator
      implementation_id: ext.python.generator
      revision: ext-gen-v1
      command:
        - "python3"
        - {:?}
      env:
        BODY_MARKER_FILE: {:?}
      timeout_ms: 15000
      components:
        - ext.propose
      effects: []
    - provider_id: ext-oracle
      implementation_id: ext.python.oracle
      revision: ext-oracle-v1
      command:
        - "python3"
        - {:?}
{oracle_env_block}      timeout_ms: 15000
      components:
        - oracle.verify
        - oracle.calibrate
      effects: []
policy:
  mode: embedded
{driver_line}  seed: 77
  cases: 16
  max_steps: 8
  min_reach:
    - state.ext_init
    - state.ext_verified
  calibration_mutants:
{mutant_lines}"#,
        spec.generator_script.display().to_string(),
        spec.marker_file.display().to_string(),
        spec.oracle_script.display().to_string(),
    );

    std::fs::write(manifest_path, yaml).expect("write external manifest");
}

fn setup_scripts(dir: &Path) -> (PathBuf, PathBuf) {
    let gen_path = dir.join("generator_plugin.py");
    let oracle_path = dir.join("oracle_plugin.py");
    std::fs::write(&gen_path, GENERATOR_PY).expect("write generator script");
    std::fs::write(&oracle_path, ORACLE_PY).expect("write oracle script");
    (gen_path, oracle_path)
}

#[test]
#[allow(clippy::too_many_lines)]
fn external_oracle_calibration_happy_path_embedded_and_durable_sqlite() {
    let dir = tempdir().expect("tempdir");
    let (gen_path, oracle_path) = setup_scripts(dir.path());
    let marker_file = dir.path().join("body_invoked.txt");
    let input_log = dir.path().join("calibrate_input.json");
    let manifest_path = dir.path().join("happy.telic.yaml");

    write_external_manifest(
        &manifest_path,
        &FixtureSpec {
            generator_script: &gen_path,
            oracle_script: &oracle_path,
            marker_file: &marker_file,
            oracle_env: &[
                ("ORACLE_CALIBRATE_MODE", "kill_all".to_owned()),
                (
                    "ORACLE_CALIBRATE_INPUT_LOG",
                    input_log.display().to_string(),
                ),
            ],
            oracle_driver: Some("oracle.custom_python"),
            calibration_mutants: &["mutant.ext_a", "mutant.ext_b"],
        },
    );

    let compiled = compile_manifest(&manifest_path, &[]).expect("compile succeeds");

    // 1. Embedded mode
    let report = apply_manifest(&compiled, &ApplyOptions::default()).expect("embedded apply runs");
    assert!(report.is_success(), "expected embedded success: {report:?}");
    assert_eq!(report.outcome, "completed");
    assert_eq!(report.attempts, 2);
    assert_eq!(
        report.calibration_mutants_killed,
        vec!["mutant.ext_a".to_owned(), "mutant.ext_b".to_owned()]
    );
    assert!(report.calibration_mutants_survived.is_empty());
    assert_eq!(
        report.reached_states,
        vec!["state.ext_init".to_owned(), "state.ext_verified".to_owned()]
    );
    assert!(marker_file.exists(), "Scope.body should have been invoked");

    let witness = report.witness.as_ref().expect("witness present");
    assert!(witness.independent_binding);
    assert_eq!(
        witness.body_providers,
        BTreeSet::from(["ext-generator".to_owned()])
    );
    assert_eq!(
        witness.criterion_providers,
        BTreeSet::from(["ext-oracle".to_owned()])
    );

    // Verify canonical input payload sent to external oracle.calibrate.
    let logged_input: Value =
        serde_json::from_str(&std::fs::read_to_string(&input_log).expect("read calibrate log"))
            .expect("valid JSON");
    assert_eq!(
        logged_input,
        json!({
            "seed": 77,
            "cases": 16,
            "max_steps": 8,
            "calibration_mutants": ["mutant.ext_a", "mutant.ext_b"],
            "driver": "oracle.custom_python",
        })
    );

    // 2. Durable SQLite mode
    let db_path = dir.path().join("external_oracle.sqlite");
    let durable_opts = ApplyOptions {
        input: json!({}),
        store_override: Some(format!("sqlite:{}", db_path.display())),
        run_id: Some("run:external-oracle-durable".to_owned()),
    };
    let durable_report =
        apply_manifest(&compiled, &durable_opts).expect("durable SQLite apply runs");
    assert!(
        durable_report.is_success(),
        "expected durable success: {durable_report:?}"
    );
    assert_eq!(durable_report.outcome, "completed");
    assert_eq!(durable_report.attempts, 2);
    assert_eq!(
        durable_report.calibration_mutants_killed,
        vec!["mutant.ext_a".to_owned(), "mutant.ext_b".to_owned()]
    );
    assert!(durable_report.calibration_mutants_survived.is_empty());
    assert_eq!(
        durable_report.reached_states,
        vec!["state.ext_init".to_owned(), "state.ext_verified".to_owned()]
    );
    let durable_witness = durable_report
        .witness
        .as_ref()
        .expect("durable witness present");
    assert!(durable_witness.independent_binding);
    assert_eq!(
        durable_witness.body_providers,
        BTreeSet::from(["ext-generator".to_owned()])
    );
    assert_eq!(
        durable_witness.criterion_providers,
        BTreeSet::from(["ext-oracle".to_owned()])
    );

    // 3. When policy.oracle_driver is omitted, "driver" must not be sent.
    let no_driver_log = dir.path().join("calibrate_no_driver.json");
    let no_driver_manifest = dir.path().join("no_driver.telic.yaml");
    write_external_manifest(
        &no_driver_manifest,
        &FixtureSpec {
            generator_script: &gen_path,
            oracle_script: &oracle_path,
            marker_file: &marker_file,
            oracle_env: &[
                ("ORACLE_CALIBRATE_MODE", "kill_all".to_owned()),
                (
                    "ORACLE_CALIBRATE_INPUT_LOG",
                    no_driver_log.display().to_string(),
                ),
            ],
            oracle_driver: None,
            calibration_mutants: &["mutant.ext_a"],
        },
    );
    let no_driver_compiled = compile_manifest(&no_driver_manifest, &[]).expect("compile succeeds");
    let no_driver_report =
        apply_manifest(&no_driver_compiled, &ApplyOptions::default()).expect("apply succeeds");
    assert!(no_driver_report.is_success());
    let no_driver_input: Value = serde_json::from_str(
        &std::fs::read_to_string(&no_driver_log).expect("read no-driver calibrate log"),
    )
    .expect("valid JSON");
    assert!(no_driver_input.get("driver").is_none());
}

#[test]
fn external_oracle_surviving_mutant_fails_closed_before_scope_body() {
    let dir = tempdir().expect("tempdir");
    let (gen_path, oracle_path) = setup_scripts(dir.path());
    let marker_file = dir.path().join("body_never_invoked.txt");
    let manifest_path = dir.path().join("surviving.telic.yaml");

    write_external_manifest(
        &manifest_path,
        &FixtureSpec {
            generator_script: &gen_path,
            oracle_script: &oracle_path,
            marker_file: &marker_file,
            oracle_env: &[("ORACLE_CALIBRATE_MODE", "survive_second".to_owned())],
            oracle_driver: Some("oracle.custom_python"),
            calibration_mutants: &["mutant.ext_a", "mutant.ext_b"],
        },
    );

    let compiled = compile_manifest(&manifest_path, &[]).expect("compile succeeds");
    let report = apply_manifest(&compiled, &ApplyOptions::default())
        .expect("surviving mutant returns calibration_failed report");

    assert!(!report.is_success());
    assert_eq!(report.outcome, "calibration_failed");
    assert_eq!(report.attempts, 0);
    assert_eq!(
        report.calibration_mutants_killed,
        vec!["mutant.ext_a".to_owned()]
    );
    assert_eq!(
        report.calibration_mutants_survived,
        vec!["mutant.ext_b".to_owned()]
    );
    assert!(report.witness.is_none());
    assert!(
        !marker_file.exists(),
        "Scope.body must never be invoked when calibration fails"
    );
}

#[test]
fn external_oracle_malformed_or_mismatched_responses_fail_closed() {
    struct MalformedCase<'a> {
        label: &'a str,
        oracle_env: Vec<(&'a str, String)>,
        mutants: Vec<&'a str>,
    }

    let dir = tempdir().expect("tempdir");
    let (gen_path, oracle_path) = setup_scripts(dir.path());

    let cases = [
        MalformedCase {
            label: "omitted_mutant",
            oracle_env: vec![("ORACLE_CALIBRATE_MODE", "omit_one".to_owned())],
            mutants: vec!["mutant.ext_a", "mutant.ext_b"],
        },
        MalformedCase {
            label: "unknown_mutant_id",
            oracle_env: vec![("ORACLE_CALIBRATE_MODE", "unknown_id".to_owned())],
            mutants: vec!["mutant.ext_a", "mutant.ext_b"],
        },
        MalformedCase {
            label: "duplicate_across_killed_and_survived",
            oracle_env: vec![("ORACLE_CALIBRATE_MODE", "dup_across".to_owned())],
            mutants: vec!["mutant.ext_a", "mutant.ext_b"],
        },
        MalformedCase {
            label: "duplicate_within_killed",
            oracle_env: vec![("ORACLE_CALIBRATE_MODE", "dup_killed".to_owned())],
            mutants: vec!["mutant.ext_a", "mutant.ext_b"],
        },
        MalformedCase {
            label: "extra_unknown_report_field",
            oracle_env: vec![("ORACLE_CALIBRATE_MODE", "extra_field".to_owned())],
            mutants: vec!["mutant.ext_a", "mutant.ext_b"],
        },
        MalformedCase {
            label: "duplicate_policy_mutant",
            oracle_env: vec![("ORACLE_CALIBRATE_MODE", "kill_all".to_owned())],
            mutants: vec!["mutant.ext_a", "mutant.ext_a"],
        },
        MalformedCase {
            label: "describe_revision_mismatch",
            oracle_env: vec![("ORACLE_DESCRIBE_REVISION", "ext-oracle-v999".to_owned())],
            mutants: vec!["mutant.ext_a", "mutant.ext_b"],
        },
        MalformedCase {
            label: "describe_missing_calibrate_op",
            oracle_env: vec![("ORACLE_OMIT_CALIBRATE_OP", "1".to_owned())],
            mutants: vec!["mutant.ext_a", "mutant.ext_b"],
        },
    ];

    for MalformedCase {
        label,
        oracle_env,
        mutants,
    } in cases
    {
        let marker_file = dir.path().join(format!("marker_{label}.txt"));
        let manifest_path = dir.path().join(format!("{label}.telic.yaml"));

        write_external_manifest(
            &manifest_path,
            &FixtureSpec {
                generator_script: &gen_path,
                oracle_script: &oracle_path,
                marker_file: &marker_file,
                oracle_env: &oracle_env,
                oracle_driver: None,
                calibration_mutants: &mutants,
            },
        );

        let compiled = compile_manifest(&manifest_path, &[]).expect("compile succeeds");
        let err = match apply_manifest(&compiled, &ApplyOptions::default()) {
            Ok(report) => panic!("expected fail-closed error for {label}, got {report:?}"),
            Err(err) => err,
        };
        assert!(
            matches!(err, ManifestError::Validation(_)),
            "expected ManifestError::Validation for {label}, got {err:?}"
        );
        assert!(
            !marker_file.exists(),
            "Scope.body must never be invoked on malformed calibration ({label})"
        );
    }
}

#[test]
fn builtin_example_manifests_still_pass_calibration_and_apply() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pkg_dir = repo_root.join("packages");

    let examples = [
        "examples/oracle-verification/telic.yaml",
        "examples/verifiable-coding-agent/telic.yaml",
        "examples/self-hosting-telic/telic.yaml",
    ];

    for rel_path in examples {
        let manifest_path = repo_root.join(rel_path);
        let compiled = compile_manifest(&manifest_path, std::slice::from_ref(&pkg_dir))
            .unwrap_or_else(|err| panic!("compile {rel_path} failed: {err}"));
        let report = apply_manifest(&compiled, &ApplyOptions::default())
            .unwrap_or_else(|err| panic!("apply {rel_path} failed: {err}"));
        assert!(
            report.is_success(),
            "expected {rel_path} success: {report:?}"
        );
        assert_eq!(report.outcome, "completed");
        assert!(
            !report.calibration_mutants_killed.is_empty(),
            "expected killed calibration mutants for {rel_path}"
        );
        assert!(report.calibration_mutants_survived.is_empty());
        let witness = report.witness.as_ref().expect("witness present");
        assert!(witness.independent_binding);
    }
}
