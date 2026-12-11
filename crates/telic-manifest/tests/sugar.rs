//! Integration tests for deterministic `telic.yaml` authoring sugar.

use std::path::Path;

use serde_json::json;
use telic_manifest::{
    ApplyOptions, Manifest, apply_manifest, compile_manifest, desugar_manifest_value,
    parse_strict_yaml,
};
use tempfile::tempdir;

#[test]
fn sugared_oracle_manifest_seals_to_exact_same_plan_id_as_verbose() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let verbose_path = repo_root.join("examples/oracle-verification/telic.yaml");
    let packages_dir = repo_root.join("packages");

    let verbose_compiled =
        compile_manifest(&verbose_path, std::slice::from_ref(&packages_dir)).expect("verbose");

    let dir = tempdir().expect("tempdir");
    let sugared_path = dir.path().join("telic.yaml");
    std::fs::write(
        &sugared_path,
        r#"manifest_version: "telic.manifest/1"
name: example.oracle-verification
imports:
  - "telic/oracle@1"
flow:
  entry: verify_state_machine
  components:
    - id: state_machine.propose
  effects:
    - id: state_machine.publish
      profile: on_commit
  definitions:
    - id: verify_state_machine
      body:
        steps:
          - id: ledger_convergence
            op: scope
            convergence:
              max_attempts: 4
              context_bind: attempt_ctx
            body:
              steps:
                - id: propose_ledger
                  op: call
                  component: state_machine.propose
                  input:
                    attempt_ctx: $attempt_ctx
                  bind: candidate
                - id: stage_publish
                  op: effect
                  effect: state_machine.publish
                  occurrence: "ledger-publish"
                  input: $candidate
              result: $candidate
            criterion:
              independent_binding: true
              steps:
                - id: check_oracle_laws
                  op: call
                  component: oracle.verify
                  input: $input
                  bind: verdict
              result: $verdict
            bind: verified_ledger
        result: $verified_ledger
bindings:
  providers:
    - provider_id: state-machine-proposer
      implementation_id: telic.provider.state-machine
      revision: sm-v1
      builtin: state_machine
      components: [state_machine.propose]
      effects: [state_machine.publish]
policy:
  mode: embedded
  oracle_driver: oracle.state_machine
  seed: 42
  cases: 32
  max_steps: 10
  min_reach:
    - state.init
    - state.pending_positive
    - state.withdraw_rejected
    - state.committed
    - state.reset
  calibration_mutants:
    - mutant.skip_underflow_guard
    - mutant.stale_commit_seq
    - mutant.leak_pending_on_reset
"#,
    )
    .expect("write sugared yaml");

    let sugared_compiled =
        compile_manifest(&sugared_path, std::slice::from_ref(&packages_dir)).expect("sugared");
    assert_eq!(sugared_compiled.plan_id, verbose_compiled.plan_id);

    let report = apply_manifest(
        &sugared_compiled,
        &ApplyOptions {
            run_id: Some("run:sugar-parity".to_owned()),
            ..ApplyOptions::default()
        },
    )
    .expect("apply sugared");
    assert_eq!(report.outcome, "completed");
}

#[test]
fn effect_profile_presets_expand_and_unknown_preset_fails_closed() {
    let cases = [
        ("read_only", "observational", "eager", false),
        ("on_commit", "mutating", "on_scope_commit", false),
        ("mutating_on_commit", "mutating", "on_scope_commit", false),
        (
            "on_commit_irreversible",
            "mutating",
            "on_scope_commit",
            true,
        ),
        ("requires_approval", "mutating", "explicit", false),
        ("explicit", "mutating", "explicit", false),
    ];

    for (preset, mutation, dispatch, irreversible) in cases {
        let doc = parse_strict_yaml(&format!(
            r#"manifest_version: "telic.manifest/1"
name: demo.presets
flow:
  entry: main
  effects:
    - id: demo.act
      profile: {preset}
  definitions:
    - id: main
      body:
        steps: []
        result: $input
"#
        ))
        .expect("parse yaml");
        let desugared = desugar_manifest_value(doc).expect("desugar");
        let manifest: Manifest = serde_json::from_value(desugared).expect("manifest");
        let profile = &manifest.flow.effects[0].profile;
        assert_eq!(
            serde_json::to_value(profile.mutation).unwrap(),
            json!(mutation)
        );
        assert_eq!(
            serde_json::to_value(profile.dispatch).unwrap(),
            json!(dispatch)
        );
        assert_eq!(profile.irreversible, irreversible);
        assert!(profile.keyed_idempotency);
    }

    let bad = parse_strict_yaml(
        r#"manifest_version: "telic.manifest/1"
name: demo.bad_preset
flow:
  entry: main
  effects:
    - id: demo.act
      profile: yolo_retry
  definitions:
    - id: main
      body:
        steps: []
        result: $input
"#,
    )
    .expect("parse yaml");
    let err = desugar_manifest_value(bad).expect_err("unknown preset must fail closed");
    assert!(err.to_string().contains("unknown effect profile preset"));
}

#[test]
fn expression_shorthands_handle_bindings_literals_escaping_and_containers() {
    let doc = parse_strict_yaml(
        r#"manifest_version: "telic.manifest/1"
name: demo.expr
flow:
  entry: main
  components:
    - id: demo.step
  definitions:
    - id: main
      body:
        steps:
          - id: s1
            op: call
            component: demo.step
            input:
              raw_in: $input
              price: "$$99"
              items: [$input, "fixed", 7, true]
            bind: out
        result: $out
"#,
    )
    .expect("parse yaml");
    let desugared = desugar_manifest_value(doc).expect("desugar");
    let step_input = &desugared["flow"]["definitions"][0]["body"]["steps"][0]["input"];
    assert_eq!(step_input["kind"], json!("object"));
    assert_eq!(step_input["fields"]["raw_in"], json!({"kind": "input"}));
    assert_eq!(
        step_input["fields"]["price"],
        json!({"kind": "literal", "value": "$99"})
    );
    assert_eq!(
        step_input["fields"]["items"],
        json!({
            "kind": "array",
            "items": [
                {"kind": "input"},
                {"kind": "literal", "value": "fixed"},
                {"kind": "literal", "value": 7},
                {"kind": "literal", "value": true}
            ]
        })
    );
}
