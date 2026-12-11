//! Declarative manifest compiler and apply runner for Telic.
//!
//! Provides:
//! - a pure-Rust strict `.telic.yaml` subset parser and strict `.telic.json` loader,
//! - universal 4-section `telic.manifest/1`, reusable `telic.package/1`, and `telic.apply-report/1` models,
//! - deterministic compilation (`compile_manifest`) with package import resolution, 1:1 `site_id`
//!   preservation, inline Scope criterion lifting, Plan sealing, and `ExecutionBinding::admit`,
//! - fail-closed calibration mutant gate and embedded/durable execution (`apply_manifest`).

#![forbid(unsafe_code)]

mod compiler;
mod error;
mod model;
mod providers;
mod runner;
mod subprocess;
mod sugar;
mod worktree_agent;
mod yaml;

pub use compiler::{compile_manifest, compile_manifest_value};
pub use error::{ManifestError, ManifestResult};
pub use model::{
    APPLY_REPORT_VERSION, ApplyOptions, ApplyReport, COMPILED_MANIFEST_VERSION, CompiledManifest,
    MANIFEST_VERSION, Manifest, ManifestBindings, ManifestDefinition, ManifestFlow,
    ManifestOperation, ManifestPolicy, ManifestProvider, ManifestRegion, ManifestScopeCriterion,
    ManifestStep, PACKAGE_VERSION, PackageExports, PackageManifest, SubprocessProviderSpec,
};
pub use providers::{CodingAgentPlugin, DispatchLedger, SelfHostingPlugin, build_builtin_router};
pub use runner::{apply_manifest, apply_manifest_with_ledger};
pub use subprocess::SubprocessPluginHost;
pub use sugar::desugar_manifest_value;
pub use worktree_agent::{
    WORKTREE_AGENT_IMPLEMENTATION_ID, WORKTREE_AGENT_REVISION, WorktreeCodingAgentPlugin,
};
pub use yaml::{parse_document_file, parse_strict_yaml};

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::{Value, json};
    use tempfile::tempdir;

    use crate::{ApplyOptions, apply_manifest, compile_manifest, parse_strict_yaml};

    #[test]
    fn strict_yaml_rejects_forbidden_constructs() {
        let cases = [
            ("tabs", "name:\tfoo"),
            ("anchor", "a: &anchor 1"),
            ("alias", "a: *alias"),
            ("merge_key", "<<: { a: 1 }"),
            ("tag", "a: !custom 1"),
            ("multi_doc", "---\na: 1"),
            ("float", "ratio: 1.5"),
            ("norway_yes", "enabled: yes"),
            ("norway_no", "enabled: no"),
            ("norway_on", "enabled: on"),
            ("norway_off", "enabled: off"),
            ("duplicate_key", "a: 1\na: 2"),
            ("duplicate_flow_key", "obj: { a: 1, a: 2 }"),
        ];
        for (label, doc) in cases {
            assert!(
                parse_strict_yaml(doc).is_err(),
                "expected strict YAML rejection for {label}: {doc:?}"
            );
        }
    }

    #[test]
    fn strict_yaml_parses_valid_nested_structures() {
        let yaml = r#"
manifest_version: "telic.manifest/1"
name: demo.flow
imports:
  - telic/oracle@1
policy:
  mode: embedded
  seed: 42
  enabled: true
  tags: [alpha, beta]
  meta: { owner: "telic", count: 3 }
"#;
        let val = parse_strict_yaml(yaml).expect("valid YAML parses");
        assert_eq!(val["manifest_version"], json!("telic.manifest/1"));
        assert_eq!(val["policy"]["seed"], json!(42));
        assert_eq!(val["policy"]["enabled"], json!(true));
        assert_eq!(val["policy"]["tags"], json!(["alpha", "beta"]));
        assert_eq!(val["policy"]["meta"]["count"], json!(3));
    }

    #[test]
    fn schema_validates_manifest_and_apply_report() {
        let schema_path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/manifest.schema.json");
        let schema_val: Value =
            serde_json::from_str(&std::fs::read_to_string(schema_path).expect("read schema"))
                .expect("valid JSON schema");
        let validator = jsonschema::validator_for(&schema_val).expect("schema compiles");

        let sample_report = json!({
            "report_version": "telic.apply-report/1",
            "plan_id": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
            "run_id": "run:test",
            "outcome": "completed",
            "calibration_mutants_killed": ["mutant.a"],
            "calibration_mutants_survived": [],
            "reached_states": ["state.init"],
            "attempts": 2,
            "witness": null
        });
        assert!(validator.is_valid(&sample_report));
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn inline_criterion_lifting_and_calibration_gate_fail_closed() {
        let dir = tempdir().expect("tempdir");
        let manifest_path = dir.path().join("telic.yaml");
        let yaml = r#"
manifest_version: "telic.manifest/1"
name: demo.inline-criterion
imports: []
flow:
  entry: main
  components:
    - id: state_machine.propose
      input_schema: { type: object }
      output_schema: { type: object }
      output_artifact_kind: telic.component-output/1
      requirements: {}
    - id: oracle.verify
      input_schema: { type: object }
      output_schema: { type: object }
      output_artifact_kind: telic.component-output/1
      requirements: {}
  effects: []
  definitions:
    - id: main
      input_schema: { type: object }
      output_schema: { type: object }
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
                  component: state_machine.propose
                  input:
                    kind: object
                    fields:
                      attempt_ctx: { kind: binding, name: attempt_ctx }
                  bind: candidate
              result: { kind: binding, name: candidate }
            criterion:
              independent_binding: true
              steps:
                - id: run_oracle
                  op: call
                  component: oracle.verify
                  input: { kind: input }
                  bind: verdict
              result: { kind: binding, name: verdict }
            bind: verified
        result: { kind: binding, name: verified }
bindings:
  providers:
    - provider_id: proposer
      implementation_id: telic.provider.state-machine
      revision: sm-v1
      builtin: state_machine
      components: [state_machine.propose]
      effects: []
    - provider_id: oracle
      implementation_id: telic.plugin.oracle-runner
      revision: oracle-runner-v1
      builtin: oracle
      components: [oracle.verify]
      effects: []
policy:
  mode: embedded
  oracle_driver: oracle.state_machine
  seed: 42
  cases: 32
  max_steps: 10
  min_reach: [state.init, state.committed]
  calibration_mutants:
    - mutant.skip_underflow_guard
    - mutant.stale_commit_seq
"#;
        std::fs::write(&manifest_path, yaml).expect("write manifest");

        let compiled = compile_manifest(&manifest_path, &[]).expect("compile succeeds");
        assert!(
            compiled
                .sealed_plan
                .candidate
                .definitions
                .iter()
                .any(|d| d.id == "verify_scope.criterion"),
            "inline criterion must lift to verify_scope.criterion"
        );

        let report = apply_manifest(&compiled, &ApplyOptions::default()).expect("apply runs");
        assert!(report.is_success(), "expected success: {report:?}");
        assert_eq!(report.attempts, 2);
        assert_eq!(report.calibration_mutants_killed.len(), 2);
        assert!(report.calibration_mutants_survived.is_empty());
        assert!(report.witness.is_some());

        // Now verify durable SQLite mode works end-to-end too!
        let db_path = dir.path().join("durable.sqlite");
        let durable_opts = ApplyOptions {
            input: json!({}),
            store_override: Some(format!("sqlite:{}", db_path.display())),
            run_id: Some("run:durable-test".to_owned()),
        };
        let durable_report = apply_manifest(&compiled, &durable_opts).expect("durable apply runs");
        assert!(
            durable_report.is_success(),
            "expected durable success: {durable_report:?}"
        );
        assert_eq!(durable_report.attempts, 2);
        assert!(durable_report.witness.is_some());

        // Now add an unkillable mutant and verify fail-closed calibration gate.
        let mut bad_compiled = compiled;
        bad_compiled
            .policy
            .calibration_mutants
            .push("mutant.unkillable_noop".to_owned());
        let bad_report = apply_manifest(&bad_compiled, &ApplyOptions::default())
            .expect("calibration gate returns report");
        assert!(!bad_report.is_success());
        assert_eq!(bad_report.outcome, "calibration_failed");
        assert_eq!(
            bad_report.calibration_mutants_survived,
            vec!["mutant.unkillable_noop"]
        );
        assert_eq!(bad_report.attempts, 0);
    }

    #[test]
    fn semver_package_selectors_match_major_minor_and_exact() {
        let dir = tempdir().expect("tempdir");
        for selector in ["telic/oracle@1", "telic/oracle@1.0", "telic/oracle@1.0.0"] {
            let manifest_path = dir.path().join("sel.telic.yaml");
            let yaml = format!(
                r#"
manifest_version: "telic.manifest/1"
name: test.semver-selector
imports:
  - "{selector}"
flow:
  entry: main
  definitions:
    - id: main
      input_schema: {{ type: object }}
      output_schema: {{ type: object }}
      body:
        steps:
          - id: call_verify
            op: call
            component: oracle.verify
            input: {{ kind: input }}
            bind: out
        result: {{ kind: binding, name: out }}
bindings:
  providers: []
policy:
  mode: embedded
"#
            );
            std::fs::write(&manifest_path, yaml).expect("write manifest");
            let pkg_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages");
            let compiled = compile_manifest(&manifest_path, &[pkg_dir]).expect("selector resolves");
            assert_eq!(compiled.imports, vec!["telic/oracle@1.0.0".to_owned()]);
        }

        // Mismatched major/minor/patch selectors must fail closed.
        for bad_selector in [
            "telic/oracle@2",
            "telic/oracle@1.1",
            "telic/oracle@1.0.1",
            "telic/oracle@0",
        ] {
            let manifest_path = dir.path().join("bad.telic.yaml");
            let yaml = format!(
                r#"
manifest_version: "telic.manifest/1"
name: test.semver-bad
imports:
  - "{bad_selector}"
flow:
  entry: main
  definitions:
    - id: main
      input_schema: {{ type: object }}
      output_schema: {{ type: object }}
      body:
        steps: []
        result: {{ kind: literal, value: {{}} }}
bindings:
  providers: []
policy:
  mode: embedded
"#
            );
            std::fs::write(&manifest_path, yaml).expect("write bad manifest");
            let pkg_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages");
            assert!(
                compile_manifest(&manifest_path, &[pkg_dir]).is_err(),
                "expected selector {bad_selector:?} to be rejected"
            );
        }
    }
}
