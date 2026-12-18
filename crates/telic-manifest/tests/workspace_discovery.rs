//! Unit and integration tests for workspace auto-discovery, precedence, and criterion linting.

use std::fs;
use std::path::PathBuf;

use telic_manifest::{
    Manifest, WorkspaceEnv, WorkspaceOverrides, desugar_manifest_value, discover_workspace,
    lint_manifest_criteria, parse_strict_yaml, resolve_workspace,
};
use tempfile::tempdir;

#[test]
fn discovers_workspace_upward_and_resolves_telic_subdir_root() {
    let dir = tempdir().expect("tempdir");
    let root = fs::canonicalize(dir.path()).expect("canonical root");
    let telic_dir = root.join("telic");
    fs::create_dir_all(&telic_dir).expect("create telic/");
    fs::write(
        telic_dir.join("workspace.yaml"),
        r"
workspace: demo-repo
manifest: telic/flow.yaml
state_dir: .telic
package_dirs:
  - packages
env:
  REPO_MODE: strict
",
    )
    .expect("write telic/workspace.yaml");

    let nested = root.join("src").join("nested").join("deep");
    fs::create_dir_all(&nested).expect("create nested");

    let discovered = discover_workspace(&nested)
        .expect("discover succeeds")
        .expect("workspace found");
    assert_eq!(discovered.workspace_root, root);
    assert_eq!(discovered.config_path, telic_dir.join("workspace.yaml"));
    assert_eq!(discovered.config.workspace.as_deref(), Some("demo-repo"));

    let resolved = resolve_workspace(
        &WorkspaceOverrides {
            chdir: Some(nested),
            ..WorkspaceOverrides::default()
        },
        &WorkspaceEnv::default(),
    )
    .expect("resolve succeeds");
    assert_eq!(resolved.workspace_root, root);
    assert_eq!(resolved.manifest, Some(root.join("telic/flow.yaml")));
    assert_eq!(
        resolved.store,
        Some(format!(
            "sqlite:{}",
            root.join(".telic/state.sqlite3").display()
        ))
    );
    assert_eq!(resolved.package_dirs, vec![root.join("packages")]);
    assert_eq!(
        resolved.env.get("REPO_MODE").map(String::as_str),
        Some("strict")
    );
}

#[test]
fn upward_discovery_stops_at_git_directory_and_git_file_boundaries() {
    // 1. `.git` directory boundary.
    let outer = tempdir().expect("outer");
    let outer_root = fs::canonicalize(outer.path()).expect("canon");
    fs::write(
        outer_root.join("telic.workspace.yaml"),
        "workspace: outer\nmanifest: outer.yaml\n",
    )
    .expect("write outer workspace");

    let inner = outer_root.join("inner-repo");
    let deep = inner.join("crates").join("app");
    fs::create_dir_all(inner.join(".git")).expect("create .git dir");
    fs::create_dir_all(&deep).expect("create deep");

    assert!(
        discover_workspace(&deep)
            .expect("discover stops cleanly")
            .is_none(),
        "must stop at .git directory and not leak outer workspace"
    );

    // 2. `.git` file boundary (git worktree).
    let wt = outer_root.join("inner-worktree");
    let wt_deep = wt.join("sub");
    fs::create_dir_all(&wt_deep).expect("create wt_deep");
    fs::write(wt.join(".git"), "gitdir: /tmp/fake-gitdir\n").expect("write .git file");

    assert!(
        discover_workspace(&wt_deep)
            .expect("discover stops cleanly at .git file")
            .is_none(),
        "must stop at .git file and not leak outer workspace"
    );
}

#[test]
fn fails_closed_on_conflicting_workspace_files_in_same_directory() {
    let dir = tempdir().expect("tempdir");
    fs::write(
        dir.path().join("telic.workspace.yaml"),
        "workspace: yaml-ws\n",
    )
    .expect("write yaml");
    fs::write(
        dir.path().join("telic.workspace.json"),
        r#"{"workspace":"json-ws"}"#,
    )
    .expect("write json");

    let err = discover_workspace(dir.path()).expect_err("must fail closed on conflict");
    assert!(
        err.to_string()
            .contains("conflicting workspace configuration"),
        "unexpected error: {err}"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn strict_precedence_cli_over_env_over_local_over_repo() {
    let dir = tempdir().expect("tempdir");
    let root = fs::canonicalize(dir.path()).expect("canon");
    fs::write(
        root.join("telic.workspace.yaml"),
        r"
workspace: repo-ws
default_workflow: main
workflows:
  main:
    manifest: flows/main.yaml
    kind: convergence
  alt:
    manifest: flows/alt.yaml
    description: Alternate flow
package_dirs:
  - repo-pkgs
store: .telic/repo.sqlite3
env:
  SHARED: from-repo
  REPO_ONLY: keep
",
    )
    .expect("write repo workspace");

    let dot_telic = root.join(".telic");
    fs::create_dir_all(&dot_telic).expect("create .telic");
    fs::write(
        dot_telic.join("config.local.yaml"),
        r"
default_workflow: alt
store: .telic/local.sqlite3
package_dirs:
  - local-pkgs
env:
  SHARED: from-local
  LOCAL_ONLY: yes-local
",
    )
    .expect("write local override");

    // 1. Local overrides repo workspace.
    let from_local = resolve_workspace(
        &WorkspaceOverrides {
            chdir: Some(root.clone()),
            ..WorkspaceOverrides::default()
        },
        &WorkspaceEnv::default(),
    )
    .expect("resolve local");
    assert_eq!(from_local.workflow_name.as_deref(), Some("alt"));
    assert_eq!(from_local.manifest, Some(root.join("flows/alt.yaml")));
    assert_eq!(
        from_local.store,
        Some(format!(
            "sqlite:{}",
            root.join(".telic/local.sqlite3").display()
        ))
    );
    assert_eq!(from_local.package_dirs, vec![root.join("local-pkgs")]);
    assert_eq!(
        from_local.env.get("SHARED").map(String::as_str),
        Some("from-local")
    );
    assert_eq!(
        from_local.env.get("REPO_ONLY").map(String::as_str),
        Some("keep")
    );
    assert_eq!(
        from_local.env.get("LOCAL_ONLY").map(String::as_str),
        Some("yes-local")
    );

    // 2. TELIC_* env overrides local.
    let from_env = resolve_workspace(
        &WorkspaceOverrides {
            chdir: Some(root.clone()),
            ..WorkspaceOverrides::default()
        },
        &WorkspaceEnv {
            workspace: None,
            store: Some("env.sqlite3".to_owned()),
            manifest: Some("flows/env.yaml".to_owned()),
            package_dirs: Some("env-pkgs".to_owned()),
        },
    )
    .expect("resolve env");
    assert_eq!(from_env.manifest, Some(root.join("flows/env.yaml")));
    assert_eq!(
        from_env.store,
        Some(format!("sqlite:{}", root.join("env.sqlite3").display()))
    );
    assert_eq!(from_env.package_dirs, vec![root.join("env-pkgs")]);

    // 3. CLI flags override TELIC_* env.
    let from_cli = resolve_workspace(
        &WorkspaceOverrides {
            chdir: Some(root.clone()),
            manifest: Some(PathBuf::from("flows/cli.yaml")),
            store: Some("memory".to_owned()),
            package_dirs: vec![PathBuf::from("cli-pkgs")],
            ..WorkspaceOverrides::default()
        },
        &WorkspaceEnv {
            workspace: None,
            store: Some("env.sqlite3".to_owned()),
            manifest: Some("flows/env.yaml".to_owned()),
            package_dirs: Some("env-pkgs".to_owned()),
        },
    )
    .expect("resolve cli");
    assert_eq!(from_cli.manifest, Some(root.join("flows/cli.yaml")));
    assert_eq!(from_cli.store.as_deref(), Some("memory"));
    assert_eq!(from_cli.package_dirs, vec![root.join("cli-pkgs")]);
}

#[test]
fn explicit_missing_workspace_and_unknown_fields_fail_closed() {
    let dir = tempdir().expect("tempdir");
    let missing = dir.path().join("does-not-exist.yaml");
    let err = resolve_workspace(
        &WorkspaceOverrides {
            workspace: Some(missing),
            ..WorkspaceOverrides::default()
        },
        &WorkspaceEnv::default(),
    )
    .expect_err("explicit missing workspace must fail");
    assert!(err.to_string().contains("does not exist"));

    let bad_file = dir.path().join("telic.workspace.yaml");
    fs::write(&bad_file, "unknown_key: 123\n").expect("write bad workspace");
    let err = discover_workspace(dir.path()).expect_err("unknown field must fail closed");
    assert!(err.to_string().contains("unknown field"));
}

#[test]
fn lint_manifest_criteria_detects_double_nested_candidate_and_accepts_scope_envelope() {
    let buggy_yaml = r#"
manifest_version: "telic.manifest/1"
name: test.double-candidate
flow:
  entry: main
  definitions:
    - id: main
      body:
        steps:
          - id: patch_scope
            op: scope
            body:
              steps: []
              result: $input
            criterion:
              independent_binding: true
              steps:
                - id: run_gate
                  op: call
                  component: oracle.verify_command
                  input:
                    command: ["true"]
                    candidate: $input
                  bind: verdict
              result: $verdict
            bind: out
        result: $out
"#;
    let raw = parse_strict_yaml(buggy_yaml).expect("parse buggy yaml");
    let desugared = desugar_manifest_value(raw).expect("desugar");
    let manifest: Manifest = serde_json::from_value(desugared).expect("manifest");
    let warnings = lint_manifest_criteria(&manifest);
    assert_eq!(warnings.len(), 1, "expected one lint warning: {warnings:?}");
    assert!(
        warnings[0].contains("scope_envelope: $input") && warnings[0].contains("patch_scope"),
        "unexpected warning: {}",
        warnings[0]
    );

    let clean_yaml = buggy_yaml.replace("candidate: $input", "scope_envelope: $input");
    let clean_raw = parse_strict_yaml(&clean_yaml).expect("parse clean yaml");
    let clean_desugared = desugar_manifest_value(clean_raw).expect("desugar");
    let clean_manifest: Manifest = serde_json::from_value(clean_desugared).expect("manifest");
    assert!(
        lint_manifest_criteria(&clean_manifest).is_empty(),
        "scope_envelope: $input must produce zero lint warnings"
    );
}
