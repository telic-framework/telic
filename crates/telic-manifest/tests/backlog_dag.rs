//! Unit tests for `BacklogSpec` loading, validation, and deterministic topological ordering.

use std::fs;

use telic_manifest::{backlog_task_run_id, load_backlog_file, topological_order};
use tempfile::tempdir;

#[test]
fn loads_valid_backlog_dag_and_preserves_declaration_order_for_ties() {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("backlog.yaml");
    fs::write(
        &path,
        r#"
backlog_id: sprint-1
workflow: converge
tasks:
  - id: deploy
    depends_on: [build, docs]
    input: { env: "prod" }
  - id: build
    description: Compile and verify
    depends_on: [lint]
    input: { step: "build" }
  - id: docs
    depends_on: [lint]
    input: { step: "docs" }
  - id: lint
    input: { step: "lint" }
"#,
    )
    .expect("write backlog.yaml");

    let spec = load_backlog_file(&path).expect("valid backlog loads");
    let order = topological_order(&spec).expect("dag sorts");
    let ids: Vec<&str> = order.iter().map(|&i| spec.tasks[i].id.as_str()).collect();
    assert_eq!(ids, vec!["lint", "build", "docs", "deploy"]);
    assert_eq!(
        backlog_task_run_id(&spec.backlog_id, "build"),
        "run:backlog:sprint-1:build"
    );
}

#[test]
fn rejects_cycles_unknown_dependencies_duplicates_and_unknown_fields() {
    let dir = tempdir().expect("tempdir");

    let cycle_path = dir.path().join("cycle.yaml");
    fs::write(
        &cycle_path,
        r"
backlog_id: cyclic
tasks:
  - id: a
    depends_on: [b]
  - id: b
    depends_on: [a]
",
    )
    .expect("write cycle");
    let err = load_backlog_file(&cycle_path).expect_err("cycle must fail closed");
    assert!(err.to_string().contains("cycle"), "got: {err}");

    let unknown_dep = dir.path().join("unknown-dep.yaml");
    fs::write(
        &unknown_dep,
        r"
backlog_id: bad-dep
tasks:
  - id: a
    depends_on: [missing]
",
    )
    .expect("write unknown dep");
    let err = load_backlog_file(&unknown_dep).expect_err("unknown dep must fail");
    assert!(err.to_string().contains("unknown task"), "got: {err}");

    let dup = dir.path().join("dup.yaml");
    fs::write(
        &dup,
        r"
backlog_id: dup
tasks:
  - id: a
  - id: a
",
    )
    .expect("write dup");
    let err = load_backlog_file(&dup).expect_err("duplicate id must fail");
    assert!(err.to_string().contains("duplicate task id"), "got: {err}");

    let bad_field = dir.path().join("bad-field.yaml");
    fs::write(
        &bad_field,
        r"
backlog_id: strict
extra_field: 1
tasks:
  - id: a
",
    )
    .expect("write bad field");
    let err = load_backlog_file(&bad_field).expect_err("unknown field must fail");
    assert!(err.to_string().contains("unknown field"), "got: {err}");
}
