//! Durable multi-task backlog convergence (`telic backlog run|resume|status` and
//! `telic apply --backlog <backlog.yaml>`).
//!
//! ZERO external state files: every task's live status is queried directly from the
//! durable `SQLite` `StateRoot` store under deterministic `run:backlog:<backlog_id>:<task.id>`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use telic_core::canonical_bytes;
use telic_durable::{
    DURABLE_CONTROL_VERSION, DurableCommand, DurableResponse, DurableStoreControl,
};
use telic_durable_protocol::{ContinuationStatus, execution_clock_scope};
use telic_manifest::{
    ApplyOptions, BacklogSpec, BacklogTask, DispatchLedger, MANIFEST_STORE_DOMAIN,
    ResolvedWorkspace, WorkspaceEnv, WorkspaceOverrides, apply_manifest_with_store_and_clock,
    backlog_task_run_id, compile_manifest, lint_manifest_file, load_backlog_file,
    resolve_workspace, topological_order,
};
use telic_store_sqlite::SqliteStore;

use crate::resume::{
    DEFAULT_CLI_LEASE_MS, DEFAULT_CLI_OWNER, ResumeOptions, detect_sqlite_domain,
    extract_sqlite_store_path, open_manifest_clock, resume_run,
};

/// Live or terminal status of one task inside a durable backlog run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BacklogTaskReport {
    /// Stable task identifier.
    pub task_id: String,
    /// Deterministic durable Run identity (`run:backlog:<backlog_id>:<task_id>`).
    pub run_id: String,
    /// Optional task description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Dependencies declared by this task.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    /// Current state: `"completed"`, `"pending"`, `"waiting"`, `"running"`, `"ready"`,
    /// `"failed"`, `"cancelled"`, `"blocked_by_dependency"`, `"calibration_failed"`,
    /// `"min_reach_failed"`, `"reconciliation_required"`, or `"inconclusive"`.
    pub status: String,
    /// Action taken during this invocation (`"executed"`, `"resumed"`, `"skipped_completed"`,
    /// `"skipped_blocked"`, `"inspected"`).
    pub action: String,
    /// Optional terminal result value when completed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// Optional diagnostic error message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Summary report returned by `telic backlog run|resume|status`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BacklogReport {
    /// Backlog identifier.
    pub backlog_id: String,
    /// Resolved durable `SQLite` store path.
    pub store_path: String,
    /// Overall status: `"completed"`, `"in_progress"`, or `"blocked"`.
    pub status: String,
    /// Total tasks in topological execution order.
    pub total: usize,
    /// Tasks durably `Completed` in the `SQLite` store.
    pub completed: usize,
    /// Tasks executed or resumed during this invocation.
    pub executed_now: usize,
    /// Tasks skipped because they were already `Completed`.
    pub skipped_completed: usize,
    /// Per-task status entries in deterministic topological order.
    pub tasks: Vec<BacklogTaskReport>,
}

/// Parsed CLI options for `telic backlog` or `telic apply --backlog`.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)]
pub struct BacklogCliRequest {
    /// Subcommand mode: `"run"`, `"resume"`, or `"status"`.
    pub subcommand: String,
    /// Path to the backlog YAML/JSON file.
    pub backlog_path: PathBuf,
    /// Workspace/CLI overrides.
    pub overrides: WorkspaceOverrides,
    /// Optional explicit `SQLite` domain.
    pub domain: Option<String>,
    /// Pass `--takeover` when resuming persisted `Running` tasks.
    pub takeover: bool,
    /// Pass `--reconcile` when resuming tasks with `Unknown` effects.
    pub reconcile: bool,
    /// Continue independent branches after a task failure (still blocks downstream dependents).
    pub continue_on_error: bool,
    /// Execution claim owner identity.
    pub owner: String,
    /// Execution claim lease duration in milliseconds.
    pub lease_ms: u64,
    /// Emit canonical JSON instead of human summary.
    pub as_json: bool,
}

/// CLI entrypoint for `telic backlog <run|resume|status> ...`.
pub fn run_backlog_cli(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let subcommand = args
        .first()
        .map(String::as_str)
        .ok_or("usage: telic backlog <run|resume|status> <backlog.yaml> [manifest] [options]")?;
    if matches!(subcommand, "-h" | "--help") {
        println!(
            "usage:\n  \
             telic backlog run <backlog.yaml> [manifest] [--workflow <name>] [--store sqlite:<path>] [--package-dir <dir>]... [-C <dir>] [--workspace <path>] [--takeover] [--reconcile] [--continue-on-error] [--json]\n  \
             telic backlog resume <backlog.yaml> [manifest] [same options as run]\n  \
             telic backlog status <backlog.yaml> [--store sqlite:<path>] [-C <dir>] [--workspace <path>] [--json]"
        );
        return Ok(());
    }
    if !matches!(subcommand, "run" | "resume" | "status") {
        return Err(format!(
            "unknown backlog subcommand {subcommand:?}; expected `run`, `resume`, or `status`"
        )
        .into());
    }

    let req = parse_backlog_args(subcommand, &args[1..])?;
    execute_backlog_request(&req)
}

#[allow(clippy::too_many_lines)]
fn parse_backlog_args(
    subcommand: &str,
    args: &[String],
) -> Result<BacklogCliRequest, Box<dyn std::error::Error>> {
    let mut backlog_path: Option<PathBuf> = None;
    let mut overrides = WorkspaceOverrides::default();
    let mut domain: Option<String> = None;
    let mut takeover = false;
    let mut reconcile = false;
    let mut continue_on_error = false;
    let mut owner = DEFAULT_CLI_OWNER.to_owned();
    let mut lease_ms = DEFAULT_CLI_LEASE_MS;
    let mut as_json = false;

    let mut idx = 0_usize;
    while idx < args.len() {
        match args[idx].as_str() {
            "--workflow" => {
                idx += 1;
                overrides.workflow = Some(
                    args.get(idx)
                        .ok_or("--workflow requires a workflow name")?
                        .clone(),
                );
            }
            "--store" => {
                idx += 1;
                overrides.store = Some(
                    args.get(idx)
                        .ok_or("--store requires sqlite:<path>")?
                        .clone(),
                );
            }
            "--package-dir" => {
                idx += 1;
                overrides.package_dirs.push(PathBuf::from(
                    args.get(idx)
                        .ok_or("--package-dir requires a directory path")?,
                ));
            }
            "-C" | "--chdir" => {
                idx += 1;
                overrides.chdir = Some(PathBuf::from(
                    args.get(idx)
                        .ok_or("-C/--chdir requires a directory path")?,
                ));
            }
            "--workspace" => {
                idx += 1;
                overrides.workspace = Some(PathBuf::from(
                    args.get(idx)
                        .ok_or("--workspace requires a workspace config path")?,
                ));
            }
            "--domain" => {
                idx += 1;
                domain = Some(
                    args.get(idx)
                        .ok_or("--domain requires a domain name")?
                        .clone(),
                );
            }
            "--takeover" => takeover = true,
            "--reconcile" => reconcile = true,
            "--continue-on-error" => continue_on_error = true,
            "--owner" => {
                idx += 1;
                owner.clone_from(args.get(idx).ok_or("--owner requires an owner identity")?);
            }
            "--lease-ms" => {
                idx += 1;
                let raw = args
                    .get(idx)
                    .ok_or("--lease-ms requires a positive integer")?;
                lease_ms = raw
                    .parse::<u64>()
                    .map_err(|_| format!("invalid --lease-ms value {raw:?}"))?;
                if lease_ms == 0 {
                    return Err("--lease-ms must be >= 1".into());
                }
            }
            "--json" => as_json = true,
            flag if flag.starts_with('-') => {
                return Err(format!("unknown option {flag:?} for backlog {subcommand}").into());
            }
            positional => {
                if backlog_path.is_none() {
                    backlog_path = Some(PathBuf::from(positional));
                } else if overrides.manifest.is_none() {
                    overrides.manifest = Some(PathBuf::from(positional));
                } else {
                    return Err(
                        format!("unexpected extra positional argument {positional:?}").into(),
                    );
                }
            }
        }
        idx += 1;
    }

    let backlog_path = backlog_path
        .ok_or_else(|| format!("backlog {subcommand} requires a <backlog.yaml> path"))?;

    Ok(BacklogCliRequest {
        subcommand: subcommand.to_owned(),
        backlog_path,
        overrides,
        domain,
        takeover,
        reconcile,
        continue_on_error,
        owner,
        lease_ms,
        as_json,
    })
}

/// Execute a parsed [`BacklogCliRequest`] (used by both `telic backlog` and `telic apply --backlog`).
#[allow(clippy::too_many_lines)]
pub fn execute_backlog_request(req: &BacklogCliRequest) -> Result<(), Box<dyn std::error::Error>> {
    let env = WorkspaceEnv::from_process();
    let resolved = resolve_workspace(&req.overrides, &env)?;

    let backlog_path = if req.backlog_path.is_absolute() {
        req.backlog_path.clone()
    } else {
        let from_start = resolved.start_dir.join(&req.backlog_path);
        if from_start.is_file() {
            from_start
        } else {
            resolved.workspace_root.join(&req.backlog_path)
        }
    };
    let backlog_dir = backlog_path
        .parent()
        .map_or_else(|| resolved.workspace_root.clone(), Path::to_path_buf);

    let spec = load_backlog_file(&backlog_path)?;
    let order = topological_order(&spec)?;

    let store_spec = resolved.store.as_deref().ok_or(
        "backlog requires a durable sqlite:<path> store (via --store, TELIC_STORE, or workspace store/state_dir)",
    )?;
    let store_path = extract_sqlite_store_path(store_spec)?;
    let domain = detect_sqlite_domain(&store_path, req.domain.as_deref());

    if req.subcommand == "status" {
        let report = inspect_backlog_status(&spec, &order, &store_path, &domain)?;
        emit_backlog_report(&report, req.as_json)?;
        return Ok(());
    }

    if let Some(parent) = store_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }

    let mut completed_ids: BTreeMap<String, bool> = BTreeMap::new();
    let mut task_reports: Vec<BacklogTaskReport> = Vec::with_capacity(order.len());
    let mut executed_now = 0_usize;
    let mut skipped_completed = 0_usize;
    let mut halted = false;
    let mut any_failed_or_blocked = false;

    for &idx in &order {
        let task = &spec.tasks[idx];
        let run_id = backlog_task_run_id(&spec.backlog_id, &task.id);
        let persisted = query_persisted_task_status(&store_path, &domain, &run_id)?;

        if persisted == Some(ContinuationStatus::Completed) {
            completed_ids.insert(task.id.clone(), true);
            skipped_completed += 1;
            task_reports.push(BacklogTaskReport {
                task_id: task.id.clone(),
                run_id,
                description: task.description.clone(),
                depends_on: task.depends_on.clone(),
                status: "completed".to_owned(),
                action: "skipped_completed".to_owned(),
                result: None,
                error: None,
            });
            continue;
        }

        if halted {
            any_failed_or_blocked = true;
            task_reports.push(BacklogTaskReport {
                task_id: task.id.clone(),
                run_id,
                description: task.description.clone(),
                depends_on: task.depends_on.clone(),
                status: persisted.map_or_else(|| "pending".to_owned(), format_continuation_status),
                action: "skipped_halted".to_owned(),
                result: None,
                error: None,
            });
            continue;
        }

        let missing_deps: Vec<&str> = task
            .depends_on
            .iter()
            .filter(|dep| !completed_ids.get(dep.as_str()).copied().unwrap_or(false))
            .map(String::as_str)
            .collect();
        if !missing_deps.is_empty() {
            any_failed_or_blocked = true;
            task_reports.push(BacklogTaskReport {
                task_id: task.id.clone(),
                run_id,
                description: task.description.clone(),
                depends_on: task.depends_on.clone(),
                status: "blocked_by_dependency".to_owned(),
                action: "skipped_blocked".to_owned(),
                result: None,
                error: Some(format!(
                    "upstream dependencies not completed: {}",
                    missing_deps.join(", ")
                )),
            });
            if !req.continue_on_error {
                halted = true;
            }
            continue;
        }

        let task_manifest = resolve_task_manifest(&spec, task, req, &resolved, &backlog_dir)?;

        match persisted {
            None => {
                // Fresh durable Run for this backlog task.
                for warning in lint_manifest_file(&task_manifest)? {
                    eprintln!("{warning}");
                }
                let mut compiled = compile_manifest(&task_manifest, &resolved.package_dirs)?;
                compiled.apply_workspace_env(&resolved.env);

                let mut clock = open_manifest_clock(&store_path)?;
                let scope = execution_clock_scope(&run_id)?;
                let obs = clock.observe(&scope)?;
                let store = SqliteStore::open(&store_path, &domain)?;
                let ledger = DispatchLedger::new();
                let options = ApplyOptions {
                    input: task.input.clone(),
                    store_override: Some(format!("sqlite:{}", store_path.display())),
                    run_id: Some(run_id.clone()),
                };
                let apply_report = apply_manifest_with_store_and_clock(
                    &compiled,
                    &options,
                    &ledger,
                    store,
                    clock,
                    obs.reference(),
                    &req.owner,
                    req.lease_ms,
                )?;
                executed_now += 1;
                if apply_report.is_success() {
                    completed_ids.insert(task.id.clone(), true);
                } else {
                    any_failed_or_blocked = true;
                    if !req.continue_on_error {
                        halted = true;
                    }
                }
                task_reports.push(BacklogTaskReport {
                    task_id: task.id.clone(),
                    run_id,
                    description: task.description.clone(),
                    depends_on: task.depends_on.clone(),
                    status: apply_report.outcome,
                    action: "executed".to_owned(),
                    result: apply_report.result,
                    error: apply_report.error,
                });
            }
            Some(
                ContinuationStatus::Ready
                | ContinuationStatus::Running
                | ContinuationStatus::Waiting,
            ) => {
                let res = resume_run(&ResumeOptions {
                    run_id: run_id.clone(),
                    store_path: store_path.clone(),
                    domain: Some(domain.clone()),
                    manifest: Some(task_manifest),
                    package_dirs: resolved.package_dirs.clone(),
                    workspace_env: resolved.env.clone(),
                    takeover: req.takeover,
                    reconcile: req.reconcile,
                    owner: req.owner.clone(),
                    lease_ms: req.lease_ms,
                })?;
                if res.re_executed {
                    executed_now += 1;
                }
                if res.is_completed() {
                    completed_ids.insert(task.id.clone(), true);
                } else {
                    any_failed_or_blocked = true;
                    if !req.continue_on_error {
                        halted = true;
                    }
                }
                task_reports.push(BacklogTaskReport {
                    task_id: task.id.clone(),
                    run_id,
                    description: task.description.clone(),
                    depends_on: task.depends_on.clone(),
                    status: res.status,
                    action: "resumed".to_owned(),
                    result: res.result,
                    error: res.error,
                });
            }
            Some(ContinuationStatus::Failed | ContinuationStatus::Cancelled) => {
                let status_str = format_continuation_status(persisted.unwrap());
                any_failed_or_blocked = true;
                if !req.continue_on_error {
                    halted = true;
                }
                task_reports.push(BacklogTaskReport {
                    task_id: task.id.clone(),
                    run_id,
                    description: task.description.clone(),
                    depends_on: task.depends_on.clone(),
                    status: status_str.clone(),
                    action: "skipped_blocked".to_owned(),
                    result: None,
                    error: Some(format!(
                        "persisted run already terminated with status {status_str:?}"
                    )),
                });
            }
            Some(ContinuationStatus::Completed) => unreachable!(),
        }
    }

    let completed_count = task_reports
        .iter()
        .filter(|t| t.status == "completed")
        .count();
    let overall_status = if completed_count == order.len() {
        "completed"
    } else {
        "blocked"
    };

    let report = BacklogReport {
        backlog_id: spec.backlog_id,
        store_path: store_path.display().to_string(),
        status: overall_status.to_owned(),
        total: order.len(),
        completed: completed_count,
        executed_now,
        skipped_completed,
        tasks: task_reports,
    };
    emit_backlog_report(&report, req.as_json)?;

    if any_failed_or_blocked || overall_status != "completed" {
        let first_err = report
            .tasks
            .iter()
            .find_map(|t| t.error.as_deref().map(|e| format!("{}: {e}", t.task_id)))
            .unwrap_or_else(|| format!("backlog ended with status {overall_status}"));
        return Err(first_err.into());
    }
    Ok(())
}

fn inspect_backlog_status(
    spec: &BacklogSpec,
    order: &[usize],
    store_path: &Path,
    domain: &str,
) -> Result<BacklogReport, Box<dyn std::error::Error>> {
    let mut tasks = Vec::with_capacity(order.len());
    let mut completed = 0_usize;
    let mut any_failed = false;

    for &idx in order {
        let task = &spec.tasks[idx];
        let run_id = backlog_task_run_id(&spec.backlog_id, &task.id);
        let persisted = query_persisted_task_status(store_path, domain, &run_id)?;
        let status = match persisted {
            Some(ContinuationStatus::Completed) => {
                completed += 1;
                "completed".to_owned()
            }
            Some(s @ (ContinuationStatus::Failed | ContinuationStatus::Cancelled)) => {
                any_failed = true;
                format_continuation_status(s)
            }
            Some(other) => format_continuation_status(other),
            None => "pending".to_owned(),
        };
        tasks.push(BacklogTaskReport {
            task_id: task.id.clone(),
            run_id,
            description: task.description.clone(),
            depends_on: task.depends_on.clone(),
            status,
            action: "inspected".to_owned(),
            result: None,
            error: None,
        });
    }

    let overall = if completed == order.len() {
        "completed"
    } else if any_failed {
        "blocked"
    } else {
        "in_progress"
    };

    Ok(BacklogReport {
        backlog_id: spec.backlog_id.clone(),
        store_path: store_path.display().to_string(),
        status: overall.to_owned(),
        total: order.len(),
        completed,
        executed_now: 0,
        skipped_completed: 0,
        tasks,
    })
}

fn resolve_task_manifest(
    spec: &BacklogSpec,
    task: &BacklogTask,
    req: &BacklogCliRequest,
    resolved: &ResolvedWorkspace,
    backlog_dir: &Path,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    // Precedence: task manifest/workflow > CLI manifest/workflow > backlog manifest/workflow > workspace default.
    if let Some(m) = &task.manifest {
        return Ok(resolve_backlog_relative_path(
            m,
            backlog_dir,
            &resolved.workspace_root,
        ));
    }
    if let Some(wf) = &task.workflow {
        return resolve_named_workflow(wf, resolved);
    }
    if (req.overrides.manifest.is_some() || req.overrides.workflow.is_some())
        && let Some(ref m) = resolved.manifest
    {
        return Ok(m.clone());
    }
    if let Some(m) = &spec.manifest {
        return Ok(resolve_backlog_relative_path(
            m,
            backlog_dir,
            &resolved.workspace_root,
        ));
    }
    if let Some(wf) = &spec.workflow {
        return resolve_named_workflow(wf, resolved);
    }
    if let Some(ref m) = resolved.manifest {
        return Ok(m.clone());
    }
    Err(format!(
        "no manifest configured for backlog task {:?} (pass [manifest], --workflow, set backlog/task manifest, or configure a workspace file)",
        task.id
    )
    .into())
}

fn resolve_backlog_relative_path(raw: &str, backlog_dir: &Path, workspace_root: &Path) -> PathBuf {
    let p = Path::new(raw);
    if p.is_absolute() {
        return p.to_path_buf();
    }
    let from_ws = workspace_root.join(p);
    if from_ws.is_file() {
        return from_ws;
    }
    backlog_dir.join(p)
}

fn resolve_named_workflow(
    name: &str,
    resolved: &ResolvedWorkspace,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let wf = resolved
        .workflows
        .get(name)
        .ok_or_else(|| format!("unknown workspace workflow {name:?} referenced by backlog"))?;
    let p = Path::new(&wf.manifest);
    Ok(if p.is_absolute() {
        p.to_path_buf()
    } else {
        resolved.workspace_root.join(p)
    })
}

fn query_persisted_task_status(
    store_path: &Path,
    domain: &str,
    run_id: &str,
) -> Result<Option<ContinuationStatus>, Box<dyn std::error::Error>> {
    if !store_path.is_file() {
        return Ok(None);
    }
    let store = SqliteStore::open_read_only(store_path, domain)?;
    let mut control = match DurableStoreControl::open(store) {
        Ok(ctrl) => ctrl,
        Err(err) if err.to_string().contains("durable state is not initialized") => {
            return Ok(None);
        }
        Err(err) => return Err(err.into()),
    };
    let resp = match control.submit(DurableCommand::RunCurrent {
        control_version: DURABLE_CONTROL_VERSION.to_owned(),
        run_id: run_id.to_owned(),
        expected_revision: None,
    }) {
        Ok(resp) => resp,
        Err(err) if err.to_string().contains("durable state is not initialized") => {
            return Ok(None);
        }
        Err(err) => return Err(err.into()),
    };
    match resp {
        DurableResponse::RunCurrent {
            current: Some(cur), ..
        } => Ok(Some(cur.continuation_status)),
        DurableResponse::RunCurrent { current: None, .. } => Ok(None),
        other => Err(format!("unexpected RunCurrent response: {other:?}").into()),
    }
}

fn format_continuation_status(status: ContinuationStatus) -> String {
    match status {
        ContinuationStatus::Ready => "ready",
        ContinuationStatus::Running => "running",
        ContinuationStatus::Waiting => "waiting",
        ContinuationStatus::Completed => "completed",
        ContinuationStatus::Failed => "failed",
        ContinuationStatus::Cancelled => "cancelled",
    }
    .to_owned()
}

fn emit_backlog_report(
    report: &BacklogReport,
    as_json: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if as_json {
        let canonical = canonical_bytes(report)?;
        println!("{}", String::from_utf8(canonical)?);
    } else {
        println!(
            "Backlog: {} ({}/{} completed, status={})",
            report.backlog_id, report.completed, report.total, report.status
        );
        println!("Store:   {}", report.store_path);
        println!("{:<24} {:<24} {:<18}", "TASK", "STATUS", "ACTION");
        for t in &report.tasks {
            println!("{:<24} {:<24} {:<18}", t.task_id, t.status, t.action);
            if let Some(err) = &t.error {
                println!("  error: {err}");
            }
        }
    }
    Ok(())
}

/// Helper to make `MANIFEST_STORE_DOMAIN` accessible without unused warning if needed.
#[allow(dead_code)]
pub const BACKLOG_DEFAULT_DOMAIN: &str = MANIFEST_STORE_DOMAIN;
