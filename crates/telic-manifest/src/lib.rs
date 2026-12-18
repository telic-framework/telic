//! Declarative manifest compiler and apply runner for Telic.
//!
//! Provides:
//! - a pure-Rust strict `.telic.yaml` subset parser and strict `.telic.json` loader,
//! - universal 4-section `telic.manifest/1`, reusable `telic.package/1`, and `telic.apply-report/1` models,
//! - deterministic compilation (`compile_manifest`) with package import resolution, 1:1 `site_id`
//!   preservation, inline Scope criterion lifting, Plan sealing, and `ExecutionBinding::admit`,
//! - fail-closed calibration mutant gate and embedded/durable execution (`apply_manifest`).

#![forbid(unsafe_code)]

mod backlog;
mod compiler;
mod error;
mod model;
mod providers;
mod runner;
mod subprocess;
mod sugar;
mod workspace;
mod worktree_agent;
mod yaml;

pub use backlog::{
    BacklogSpec, BacklogTask, backlog_task_run_id, load_backlog_file, topological_order,
    validate_backlog_spec,
};
pub use compiler::{
    compile_manifest, compile_manifest_value, lint_manifest_criteria, lint_manifest_file,
};
pub use error::{ManifestError, ManifestResult};
pub use model::{
    APPLY_REPORT_VERSION, ApplyOptions, ApplyReport, COMPILED_MANIFEST_VERSION,
    CalibrationMutantSpec, CalibrationSuiteSpec, CompiledManifest, MANIFEST_VERSION, Manifest,
    ManifestBindings, ManifestDefinition, ManifestFlow, ManifestOperation, ManifestPolicy,
    ManifestProvider, ManifestRegion, ManifestScopeCriterion, ManifestStep, MutantSpec,
    PACKAGE_VERSION, PackageExports, PackageManifest, SubprocessProviderSpec,
};
pub use providers::{CodingAgentPlugin, DispatchLedger, SelfHostingPlugin, build_builtin_router};
pub use runner::{
    MANIFEST_CLOCK_DOMAIN, MANIFEST_CLOCK_SOURCE_ID, MANIFEST_STORE_DOMAIN, apply_manifest,
    apply_manifest_with_ledger, apply_manifest_with_store_and_clock,
};
pub use subprocess::SubprocessPluginHost;
pub use sugar::desugar_manifest_value;
pub use workspace::{
    DiscoveredWorkspace, LOCAL_OVERRIDE_CANDIDATES, LocalWorkspaceConfig, ResolvedWorkspace,
    WORKSPACE_CANDIDATES, WorkspaceConfig, WorkspaceEnv, WorkspaceOverrides, WorkspaceWorkflow,
    discover_workspace, load_workspace_file, normalize_store_spec, resolve_workspace,
};
pub use worktree_agent::{
    DEFAULT_WORKTREE_EXEC_TIMEOUT_MS, PromptMode, WORKTREE_AGENT_IMPLEMENTATION_ID,
    WORKTREE_AGENT_REVISION, WorktreeCodingAgentPlugin, WorktreeExecConfig,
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

    #[test]
    #[allow(clippy::too_many_lines)]
    fn unconverged_scope_and_declared_failure_surface_diagnostic_artifact_in_apply_report() {
        let schema_path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/manifest.schema.json");
        let schema_val: Value =
            serde_json::from_str(&std::fs::read_to_string(schema_path).expect("read schema"))
                .expect("valid JSON schema");
        let validator = jsonschema::validator_for(&schema_val).expect("schema compiles");

        let dir = tempdir().expect("tempdir");

        // 1. Unconverged Scope (max_attempts: 1, attempt 1 proposes buggy state machine that violates oracle).
        let unconverged_path = dir.path().join("unconverged.telic.yaml");
        std::fs::write(
            &unconverged_path,
            r#"
manifest_version: "telic.manifest/1"
name: test.unconverged-diagnostics
flow:
  entry: main
  components:
    - id: state_machine.propose
    - id: oracle.verify
  definitions:
    - id: main
      body:
        steps:
          - id: single_attempt_scope
            op: scope
            convergence:
              max_attempts: 1
              context_bind: attempt_ctx
            body:
              steps:
                - id: propose
                  op: call
                  component: state_machine.propose
                  input:
                    attempt_ctx: $attempt_ctx
                  bind: candidate
              result: $candidate
            criterion:
              independent_binding: true
              steps:
                - id: check
                  op: call
                  component: oracle.verify
                  input: $input
                  bind: verdict
              result: $verdict
            bind: out
        result: $out
bindings:
  providers:
    - provider_id: proposer
      implementation_id: telic.provider.state-machine
      revision: sm-v1
      builtin: state_machine
      components: [state_machine.propose]
    - provider_id: oracle
      implementation_id: telic.plugin.oracle-runner
      revision: oracle-runner-v1
      builtin: oracle
      components: [oracle.verify]
policy:
  mode: embedded
"#,
        )
        .expect("write unconverged yaml");

        let compiled = compile_manifest(&unconverged_path, &[]).expect("compile unconverged");

        // Embedded mode
        let emb_report = apply_manifest(&compiled, &ApplyOptions::default()).expect("embedded run");
        assert!(!emb_report.is_success());
        assert_eq!(emb_report.outcome, "failed");
        assert_eq!(emb_report.attempts, 1);
        let emb_diag = emb_report
            .diagnostic_artifact
            .as_ref()
            .expect("embedded diagnostic_artifact present");
        assert_eq!(emb_diag["status"], json!("violated"));
        assert!(emb_diag["fingerprint"]["law"].as_str().is_some());
        assert!(emb_diag["fingerprint"]["checkpoint"].as_str().is_some());
        assert!(emb_diag["fingerprint"]["code"].as_str().is_some());
        assert!(emb_diag.get("counterexample").is_some());
        let emb_err = emb_report.error.as_deref().expect("error string present");
        assert!(
            emb_err.contains("[law=") && emb_err.contains("counterexample="),
            "expected fingerprint and counterexample in error summary, got: {emb_err}"
        );
        assert!(
            validator.is_valid(&serde_json::to_value(&emb_report).expect("serialize report")),
            "ApplyReport with diagnostic_artifact must validate against manifest.schema.json"
        );

        // Durable SQLite mode
        let db_path = dir.path().join("unconverged.sqlite");
        let dur_report = apply_manifest(
            &compiled,
            &ApplyOptions {
                input: json!({}),
                store_override: Some(format!("sqlite:{}", db_path.display())),
                run_id: Some("run:unconverged-durable".to_owned()),
            },
        )
        .expect("durable run");
        assert!(!dur_report.is_success());
        assert_eq!(dur_report.outcome, "failed");
        assert_eq!(dur_report.diagnostic_artifact.as_ref(), Some(emb_diag));
        let dur_err = dur_report.error.as_deref().expect("durable error present");
        assert!(
            dur_err.contains("[law=") && dur_err.contains("counterexample="),
            "expected fingerprint and counterexample in durable error summary, got: {dur_err}"
        );

        // 2. DeclaredFailure from a subprocess component returning expected_failure.
        let fail_plugin = dir.path().join("fail_plugin.py");
        std::fs::write(
            &fail_plugin,
            r#"import json, sys
req = json.loads(sys.stdin.read())
if req.get("type") == "describe":
    resp = {
        "type": "manifest",
        "manifest": {
            "plugin_version": "telic.plugin/1",
            "implementation_id": "test.declared-fail",
            "components": {"app.validate": {"implementation_revision": "v1"}},
            "effects": {},
        },
    }
else:
    resp = {
        "type": "expected_failure",
        "error": {
            "code": "quota_exceeded",
            "message": "monthly budget exhausted at 1000 units",
        },
    }
sys.stdout.write(json.dumps(resp, separators=(",", ":")))
"#,
        )
        .expect("write fail plugin");

        let declared_path = dir.path().join("declared_fail.telic.yaml");
        std::fs::write(
            &declared_path,
            r#"
manifest_version: "telic.manifest/1"
name: test.declared-failure
flow:
  entry: main
  components:
    - id: app.validate
  definitions:
    - id: main
      body:
        steps:
          - id: check_quota
            op: call
            component: app.validate
            input: $input
            bind: res
        result: $res
bindings:
  providers:
    - provider_id: validator
      implementation_id: test.declared-fail
      revision: v1
      command: ["python3", "${MANIFEST_DIR}/fail_plugin.py"]
      components: [app.validate]
policy:
  mode: durable
  store: memory
"#,
        )
        .expect("write declared fail yaml");

        let declared_compiled =
            compile_manifest(&declared_path, &[]).expect("compile declared fail");
        let declared_report =
            apply_manifest(&declared_compiled, &ApplyOptions::default()).expect("run declared");
        assert!(!declared_report.is_success());
        assert_eq!(declared_report.outcome, "failed");
        assert_eq!(
            declared_report.diagnostic_artifact,
            Some(json!({
                "code": "quota_exceeded",
                "message": "monthly budget exhausted at 1000 units"
            }))
        );
        let declared_err = declared_report.error.as_deref().unwrap_or_default();
        assert!(declared_err.contains("quota_exceeded"));
        assert!(declared_err.contains("monthly budget exhausted at 1000 units"));
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn package_imports_prune_unreferenced_exports_while_catching_typos_and_missing_bindings() {
        let dir = tempdir().expect("tempdir");
        let pkgs_root = dir.path().join("packages");
        let custom_pkg_dir = pkgs_root.join("acme/shared-kit");
        std::fs::create_dir_all(&custom_pkg_dir).expect("mkdir package");

        let plugin_py = dir.path().join("kit_plugin.py");
        std::fs::write(
            &plugin_py,
            r#"import json, sys
req = json.loads(sys.stdin.read())
t = req.get("type")
if t == "describe":
    resp = {
        "type": "manifest",
        "manifest": {
            "plugin_version": "telic.plugin/1",
            "implementation_id": "kit.provider",
            "components": {"kit.used_comp": {"implementation_revision": "v1"}},
            "effects": {"kit.used_eff": {"implementation_revision": "v1", "can_reconcile": True}},
        },
    }
elif t == "call":
    resp = {"type": "call_result", "value": {"echo": req.get("input")}}
elif t == "prepare_effect":
    resp = {"type": "prepared"}
elif t == "dispatch_effect":
    resp = {"type": "effect_result", "attempt": req["attempt"], "outcome": "applied", "value": {"ok": True}}
else:
    resp = {"type": "defect", "code": "unexpected", "message": str(t)}
sys.stdout.write(json.dumps(resp, separators=(",", ":")))
"#,
        )
        .expect("write kit plugin");

        // Package exports 3 components and 3 effects with NO default_providers.
        std::fs::write(
            custom_pkg_dir.join("package.telic.yaml"),
            r#"
package_version: "telic.package/1"
package_id: "acme/shared-kit@1.0.0"
exports:
  components:
    - id: kit.used_comp
      input_schema: { type: object }
      output_schema: { type: object }
      output_artifact_kind: telic.component-output/1
      requirements: {}
    - id: kit.unused_comp_b
      input_schema: { type: object }
      output_schema: { type: object }
      output_artifact_kind: telic.component-output/1
      requirements: {}
    - id: kit.unused_comp_c
      input_schema: { type: object }
      output_schema: { type: object }
      output_artifact_kind: telic.component-output/1
      requirements: {}
  effects:
    - id: kit.used_eff
      input_schema: { type: object }
      output_schema: { type: object }
      profile:
        mutation: mutating
        dispatch: on_scope_commit
        reconciliation: queryable
        keyed_idempotency: true
        irreversible: false
      requirements: {}
    - id: kit.unused_eff_b
      input_schema: { type: object }
      output_schema: { type: object }
      profile:
        mutation: mutating
        dispatch: on_scope_commit
        reconciliation: queryable
        keyed_idempotency: true
        irreversible: false
      requirements: {}
    - id: kit.unused_eff_c
      input_schema: { type: object }
      output_schema: { type: object }
      profile:
        mutation: mutating
        dispatch: on_scope_commit
        reconciliation: queryable
        keyed_idempotency: true
        irreversible: false
      requirements: {}
  definitions: []
  default_providers: []
"#,
        )
        .expect("write package.telic.yaml");

        // 1. Referencing and binding ONLY 1 component and 1 effect succeeds cleanly!
        let ok_manifest = dir.path().join("consumer_ok.telic.yaml");
        std::fs::write(
            &ok_manifest,
            r#"
manifest_version: "telic.manifest/1"
name: test.partial-package-consumer
imports:
  - "acme/shared-kit@1"
flow:
  entry: main
  definitions:
    - id: main
      body:
        steps:
          - id: s1
            op: call
            component: kit.used_comp
            input: $input
            bind: out
          - id: s2
            op: effect
            effect: kit.used_eff
            occurrence: "eff-1"
            input: $out
        result: $out
bindings:
  providers:
    - provider_id: kit-host
      implementation_id: kit.provider
      revision: v1
      command: ["python3", "${MANIFEST_DIR}/kit_plugin.py"]
      components: [kit.used_comp]
      effects: [kit.used_eff]
policy:
  mode: embedded
"#,
        )
        .expect("write consumer_ok");

        let compiled = compile_manifest(&ok_manifest, std::slice::from_ref(&pkgs_root))
            .expect("partial package binding compiles");
        assert_eq!(compiled.sealed_plan.candidate.components.len(), 1);
        assert_eq!(
            compiled.sealed_plan.candidate.components[0].id,
            "kit.used_comp"
        );
        assert_eq!(compiled.sealed_plan.candidate.effects.len(), 1);
        assert_eq!(compiled.sealed_plan.candidate.effects[0].id, "kit.used_eff");

        let report = apply_manifest(
            &compiled,
            &ApplyOptions {
                input: json!({"hello": "world"}),
                ..ApplyOptions::default()
            },
        )
        .expect("partial package apply succeeds");
        assert!(report.is_success(), "expected completed: {report:?}");
        assert_eq!(report.result, Some(json!({"echo": {"hello": "world"}})));

        // 2. Typo in `bindings.providers` (unreferenced unknown component) MUST fail closed!
        let typo_manifest = dir.path().join("consumer_typo.telic.yaml");
        std::fs::write(
            &typo_manifest,
            r#"
manifest_version: "telic.manifest/1"
name: test.typo-provider
imports:
  - "acme/shared-kit@1"
flow:
  entry: main
  definitions:
    - id: main
      body:
        steps:
          - id: s1
            op: call
            component: kit.used_comp
            input: $input
            bind: out
        result: $out
bindings:
  providers:
    - provider_id: kit-host
      implementation_id: kit.provider
      revision: v1
      command: ["python3", "${MANIFEST_DIR}/kit_plugin.py"]
      components: [kit.used_comp, kit.typo_nonexistent]
policy:
  mode: embedded
"#,
        )
        .expect("write consumer_typo");
        let typo_err = compile_manifest(&typo_manifest, std::slice::from_ref(&pkgs_root))
            .expect_err("typo in bindings.providers must fail closed");
        assert!(
            typo_err
                .to_string()
                .contains("unknown component contract \"kit.typo_nonexistent\""),
            "unexpected typo error: {typo_err}"
        );

        // 3. Missing binding for a *referenced* package export MUST still fail closed!
        let missing_ref_manifest = dir.path().join("consumer_missing_ref.telic.yaml");
        std::fs::write(
            &missing_ref_manifest,
            r#"
manifest_version: "telic.manifest/1"
name: test.missing-referenced-binding
imports:
  - "acme/shared-kit@1"
flow:
  entry: main
  definitions:
    - id: main
      body:
        steps:
          - id: s1
            op: call
            component: kit.used_comp
            input: $input
            bind: a
          - id: s2
            op: call
            component: kit.unused_comp_b
            input: $a
            bind: b
        result: $b
bindings:
  providers:
    - provider_id: kit-host
      implementation_id: kit.provider
      revision: v1
      command: ["python3", "${MANIFEST_DIR}/kit_plugin.py"]
      components: [kit.used_comp]
policy:
  mode: embedded
"#,
        )
        .expect("write consumer_missing_ref");
        assert!(
            compile_manifest(&missing_ref_manifest, std::slice::from_ref(&pkgs_root)).is_err(),
            "missing binding for referenced package export must fail closed"
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn multi_driver_calibration_suites_and_manifest_dir_interpolation_work_end_to_end() {
        let schema_path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/manifest.schema.json");
        let schema_val: Value =
            serde_json::from_str(&std::fs::read_to_string(schema_path).expect("read schema"))
                .expect("valid JSON schema");
        let validator = jsonschema::validator_for(&schema_val).expect("schema compiles");

        let dir = tempdir().expect("tempdir");
        let sub_manifest_dir = dir.path().join("workflows/sub");
        let scripts_dir = sub_manifest_dir.join("scripts");
        let work_dir = sub_manifest_dir.join("work");
        std::fs::create_dir_all(&scripts_dir).expect("mkdir scripts");
        std::fs::create_dir_all(&work_dir).expect("mkdir work");

        let echo_script = scripts_dir.join("echo_cwd_plugin.py");
        std::fs::write(
            &echo_script,
            r#"import json, os, sys
req = json.loads(sys.stdin.read())
if req.get("type") == "describe":
    resp = {
        "type": "manifest",
        "manifest": {
            "plugin_version": "telic.plugin/1",
            "implementation_id": "test.manifest-dir-echo",
            "components": {"env.inspect": {"implementation_revision": "v1"}},
            "effects": {},
        },
    }
else:
    resp = {
        "type": "call_result",
        "value": {
            "cwd": os.getcwd(),
            "asset_dir": os.environ.get("ASSET_DIR"),
        },
    }
sys.stdout.write(json.dumps(resp, separators=(",", ":")))
"#,
        )
        .expect("write echo script");

        let manifest_path = sub_manifest_dir.join("multi_suite.telic.json");
        let manifest_json = json!({
            "manifest_version": "telic.manifest/1",
            "name": "test.multi-calibration-and-manifest-dir",
            "imports": [],
            "flow": {
                "entry": "main",
                "components": [
                    {
                        "id": "env.inspect",
                        "input_schema": { "type": "object" },
                        "output_schema": { "type": "object" },
                        "output_artifact_kind": "telic.component-output/1",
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
                                    "id": "inspect_env",
                                    "op": "call",
                                    "component": "env.inspect",
                                    "input": { "kind": "input" },
                                    "bind": "info"
                                }
                            ],
                            "result": { "kind": "binding", "name": "info" }
                        }
                    }
                ],
                "metadata": {}
            },
            "bindings": {
                "providers": [
                    {
                        "provider_id": "echo-host",
                        "implementation_id": "test.manifest-dir-echo",
                        "revision": "v1",
                        "command": ["python3", "${MANIFEST_DIR}/scripts/echo_cwd_plugin.py"],
                        "cwd": "${MANIFEST_DIR}/work",
                        "env": {
                            "ASSET_DIR": "${MANIFEST_DIR}/scripts"
                        },
                        "components": ["env.inspect"],
                        "effects": [],
                        "can_reconcile": true,
                        "properties": {}
                    }
                ]
            },
            "policy": {
                "mode": "embedded",
                "seed": 42,
                "cases": 32,
                "max_steps": 10,
                "calibration_suites": [
                    {
                        "oracle_driver": "oracle.state_machine",
                        "min_kill_rate": 1.0,
                        "mutants": [
                            "mutant.skip_underflow_guard",
                            {
                                "id": "mutant.stale_commit_seq",
                                "description": "drops monotonic commit sequence advance"
                            }
                        ]
                    },
                    {
                        "oracle_driver": "oracle.patch_safety",
                        "mutants": [
                            "mutant.bypass_bounds_check",
                            "mutant.allow_path_escape"
                        ]
                    }
                ]
            }
        });
        assert!(
            validator.is_valid(&manifest_json),
            "manifest with calibration_suites must validate against manifest.schema.json"
        );
        std::fs::write(
            &manifest_path,
            serde_json::to_string_pretty(&manifest_json).unwrap(),
        )
        .expect("write multi_suite.telic.json");

        let compiled = compile_manifest(&manifest_path, &[]).expect("compile multi_suite");
        let canon_manifest_dir = std::fs::canonicalize(&sub_manifest_dir).expect("canon dir");
        let canon_work_dir = std::fs::canonicalize(&work_dir).expect("canon work dir");
        let exec_spec = &compiled.provider_execs["echo-host"];
        assert_eq!(
            exec_spec.command[1],
            format!(
                "{}/scripts/echo_cwd_plugin.py",
                canon_manifest_dir.display()
            )
        );
        assert_eq!(
            exec_spec.cwd.as_deref(),
            Some(format!("{}/work", canon_manifest_dir.display()).as_str())
        );

        let report = apply_manifest(&compiled, &ApplyOptions::default()).expect("apply succeeds");
        assert!(report.is_success(), "expected success: {report:?}");
        assert_eq!(
            report.calibration_mutants_killed,
            vec![
                "mutant.skip_underflow_guard",
                "mutant.stale_commit_seq",
                "mutant.bypass_bounds_check",
                "mutant.allow_path_escape",
            ]
        );
        assert!(report.calibration_mutants_survived.is_empty());
        let res = report.result.expect("result value");
        assert_eq!(
            std::fs::canonicalize(res["cwd"].as_str().expect("cwd str")).expect("canon actual cwd"),
            canon_work_dir
        );
        assert_eq!(
            res["asset_dir"],
            json!(format!("{}/scripts", canon_manifest_dir.display()))
        );

        // Verify `min_kill_rate: 0.5` allows 1 of 2 killed, while `min_kill_rate: 0.9` fails closed.
        let mut half_rate = compiled.clone();
        half_rate.policy.calibration_suites = vec![crate::CalibrationSuiteSpec {
            oracle_driver: "oracle.state_machine".to_owned(),
            min_kill_rate: Some(0.5),
            mutants: vec![
                crate::CalibrationMutantSpec::Id("mutant.skip_underflow_guard".to_owned()),
                crate::CalibrationMutantSpec::Id("mutant.unkillable_noop".to_owned()),
            ],
        }];
        let half_report =
            apply_manifest(&half_rate, &ApplyOptions::default()).expect("half rate apply");
        assert!(half_report.is_success());
        assert_eq!(
            half_report.calibration_mutants_killed,
            vec!["mutant.skip_underflow_guard"]
        );
        assert_eq!(
            half_report.calibration_mutants_survived,
            vec!["mutant.unkillable_noop"]
        );

        let mut strict_rate = half_rate;
        strict_rate.policy.calibration_suites[0].min_kill_rate = Some(0.9);
        let strict_report =
            apply_manifest(&strict_rate, &ApplyOptions::default()).expect("strict rate apply");
        assert!(!strict_report.is_success());
        assert_eq!(strict_report.outcome, "calibration_failed");
        assert_eq!(strict_report.attempts, 0);

        // Verify `${MANIFEST_DIR}` without a manifest directory fails closed.
        let raw_manifest: crate::Manifest =
            serde_json::from_value(manifest_json).expect("deserialize manifest");
        let no_dir_err = crate::compile_manifest_value(raw_manifest, None, &[])
            .expect_err("missing manifest_dir must fail closed when ${MANIFEST_DIR} is used");
        assert!(no_dir_err.to_string().contains("${MANIFEST_DIR}"));
    }
}
