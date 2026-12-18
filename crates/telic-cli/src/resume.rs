//! Single-run durable recovery (`telic resume`) and shared `SQLite` store/clock helpers.
//!
//! Shares the exact `SqliteStore` (`"manifest-apply"`) and co-located `SqliteClock`
//! (`<store_path>.clock.sqlite3`) used by durable `telic apply` and `telic backlog`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use telic_clock_system::SqliteClock;
use telic_core::{
    ArtifactRef, ReconciliationResolution, RunExecutionStatus, canonical_bytes, sha256_bytes,
};
use telic_durable::{
    DURABLE_CONTROL_VERSION, DurableBoundary, DurableCommand, DurableProviderControl,
    DurableResponse, DurableRuntimeControl, DurableStore, DurableStoreControl,
    MAX_DURABLE_QUERY_PAGE_BYTES, MAX_DURABLE_QUERY_PAGE_ITEMS, OutboxState, WaitState,
};
use telic_durable_protocol::{ContinuationStatus, ExecutionClaimRequest, execution_clock_scope};
use telic_manifest::{
    CompiledManifest, DispatchLedger, MANIFEST_CLOCK_DOMAIN, MANIFEST_CLOCK_SOURCE_ID,
    MANIFEST_STORE_DOMAIN, WorkspaceEnv, WorkspaceOverrides, build_builtin_router,
    compile_manifest, lint_manifest_file, resolve_workspace,
};
use telic_runtime::{
    BoundPluginHost, EffectProviderAttempt, EffectReconciliationDecision,
    ExecutionBindingAdmission, PluginRequest, PluginResponse, decode_strict_json_value,
};
use telic_store_sqlite::SqliteStore;

/// Default driver owner identity for `telic resume` and durable `telic apply`.
pub const DEFAULT_CLI_OWNER: &str = "driver:telic-cli";
/// Default execution claim lease duration in milliseconds (60 seconds).
pub const DEFAULT_CLI_LEASE_MS: u64 = 60_000;

/// Options for resuming a single persisted durable Run.
#[derive(Debug, Clone)]
pub struct ResumeOptions {
    /// Target Run identity to inspect/resume.
    pub run_id: String,
    /// Path to the durable `SQLite` store file.
    pub store_path: PathBuf,
    /// Optional explicit `SQLite` domain override (auto-probes `manifest-apply` / `default` when `None`).
    pub domain: Option<String>,
    /// Optional manifest path needed when driving `Ready`, `--takeover`, or `--reconcile`.
    pub manifest: Option<PathBuf>,
    /// Package search directories for compiling `manifest`.
    pub package_dirs: Vec<PathBuf>,
    /// Workspace environment variables merged into subprocess providers.
    pub workspace_env: BTreeMap<String, String>,
    /// Explicitly request expiry-proven takeover of a persisted `Running` Run.
    pub takeover: bool,
    /// Explicitly observe and settle persisted `Unknown` effects before resuming.
    pub reconcile: bool,
    /// Execution claim owner identity.
    pub owner: String,
    /// Execution claim lease duration in milliseconds.
    pub lease_ms: u64,
}

/// Summary of one parked wait reported by `telic resume`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParkedWaitInfo {
    /// Stable wait identity.
    pub wait_id: String,
    /// Wait lifecycle state.
    pub state: String,
    /// Optional wait source metadata decoded from the persisted wait condition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Value>,
}

/// Summary of an active `Running` execution claim preventing blind resume.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveClaimInfo {
    /// Current claim owner identity.
    pub owner: String,
    /// Exact persisted execution fence.
    pub fence: u64,
    /// Logical expiration timestamp (Unix ms) on the co-located clock.
    pub logical_expires_at: u64,
}

/// Structured result returned by `telic resume`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResumeReport {
    /// Target Run identity.
    pub run_id: String,
    /// Sealed Plan identity pinned to this Run.
    pub plan_id: String,
    /// High-level status: `"completed"`, `"waiting"`, `"running_claimed"`,
    /// `"reconciliation_required"`, `"inconclusive"`, `"failed"`, or `"cancelled"`.
    pub status: String,
    /// Whether this invocation executed or transitioned the Run (false when already terminal/parked).
    pub re_executed: bool,
    /// Terminal Run result when `status == "completed"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    /// Parked wait conditions when `status == "waiting"`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parked_waits: Vec<ParkedWaitInfo>,
    /// Unresolved `Unknown` effect intent IDs when `status == "reconciliation_required"`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unknown_effects: Vec<String>,
    /// Effect intent IDs settled during `--reconcile`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reconciled_effects: Vec<String>,
    /// Active claim metadata when `status == "running_claimed"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_claim: Option<ActiveClaimInfo>,
    /// Optional decoded terminal diagnostic artifact (e.g. `CriterionVerdict`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostic_artifact: Option<Value>,
    /// Optional human-readable error or next-step guidance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl ResumeReport {
    /// Returns `true` iff the Run is durably `Completed`.
    pub fn is_completed(&self) -> bool {
        self.status == "completed"
    }
}

/// Derive the co-located `SqliteClock` file path for a durable `SqliteStore` file.
#[must_use]
pub fn co_located_clock_path(store_path: &Path) -> PathBuf {
    let mut os = store_path.as_os_str().to_os_string();
    os.push(".clock.sqlite3");
    PathBuf::from(os)
}

/// Compute the deterministic `source_generation` digest for the manifest logical clock.
#[must_use]
pub fn manifest_clock_generation() -> String {
    format!("sha256:{}", sha256_bytes(MANIFEST_CLOCK_DOMAIN.as_bytes()))
}

/// Open or create the co-located `SqliteClock` paired with `store_path`.
///
/// # Errors
///
/// Returns an I/O or `SqliteClock` initialization error.
pub fn open_manifest_clock(store_path: &Path) -> Result<SqliteClock, Box<dyn std::error::Error>> {
    let clock_path = co_located_clock_path(store_path);
    if let Some(parent) = clock_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let clock = SqliteClock::open(
        &clock_path,
        MANIFEST_CLOCK_SOURCE_ID,
        manifest_clock_generation(),
    )?;
    Ok(clock)
}

/// Extract a concrete `SQLite` file path from a normalized store selector (`sqlite:<path>`).
///
/// # Errors
///
/// Returns an error if the store selector is `"memory"`, `"dir:..."`, or empty.
pub fn extract_sqlite_store_path(store_spec: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    if store_spec == "memory" {
        return Err(
            "persistent sqlite:<path> store is required (in-memory store cannot be resumed)".into(),
        );
    }
    if let Some(rest) = store_spec.strip_prefix("sqlite:") {
        if rest.trim().is_empty() {
            return Err("sqlite: store specification requires a path".into());
        }
        return Ok(PathBuf::from(rest));
    }
    if store_spec.starts_with("dir:") || store_spec.starts_with("directory:") {
        return Err(format!("unsupported store {store_spec:?}; expected sqlite:<path>").into());
    }
    Ok(PathBuf::from(store_spec))
}

/// Detect which `SQLite` domain (`"manifest-apply"` vs `"default"`) holds initialized state.
pub fn detect_sqlite_domain(store_path: &Path, explicit_domain: Option<&str>) -> String {
    if let Some(domain) = explicit_domain {
        return domain.to_owned();
    }
    if store_path.is_file() {
        for candidate in [MANIFEST_STORE_DOMAIN, "default"] {
            if let Ok(mut store) = SqliteStore::open_read_only(store_path, candidate)
                && matches!(store.load_head(), Ok(Some(_)))
            {
                return candidate.to_owned();
            }
        }
    }
    MANIFEST_STORE_DOMAIN.to_owned()
}

/// CLI entrypoint for `telic resume`.
#[allow(clippy::too_many_lines)]
pub fn run_resume_cli(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut overrides = WorkspaceOverrides::default();
    let mut run_id: Option<String> = None;
    let mut domain: Option<String> = None;
    let mut takeover = false;
    let mut reconcile = false;
    let mut owner = DEFAULT_CLI_OWNER.to_owned();
    let mut lease_ms = DEFAULT_CLI_LEASE_MS;
    let mut as_json = false;

    let mut idx = 0_usize;
    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => {
                println!(
                    "usage: telic resume --run <run-id> [manifest] [--workflow <name>] \
                     [--store sqlite:<path>] [--package-dir <dir>]... [-C|--chdir <dir>] \
                     [--workspace <path>] [--domain <domain>] [--takeover] [--reconcile] \
                     [--owner <id>] [--lease-ms <ms>] [--json]"
                );
                return Ok(());
            }
            "--run" | "--run-id" => {
                idx += 1;
                run_id = Some(
                    args.get(idx)
                        .ok_or("--run requires a run identity")?
                        .clone(),
                );
            }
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
                return Err(format!("unknown option {flag:?} for resume").into());
            }
            positional => {
                if overrides
                    .manifest
                    .replace(PathBuf::from(positional))
                    .is_some()
                {
                    return Err("resume accepts at most one positional manifest path".into());
                }
            }
        }
        idx += 1;
    }

    let run_id = run_id.ok_or("resume requires --run <run-id>")?;
    let env = WorkspaceEnv::from_process();
    let resolved = resolve_workspace(&overrides, &env)?;
    let store_spec = resolved.store.ok_or(
        "resume requires --store sqlite:<path> (or a workspace configuration with a persistent store)",
    )?;
    let store_path = extract_sqlite_store_path(&store_spec)?;

    let report = resume_run(&ResumeOptions {
        run_id,
        store_path,
        domain,
        manifest: resolved.manifest,
        package_dirs: resolved.package_dirs,
        workspace_env: resolved.env,
        takeover,
        reconcile,
        owner,
        lease_ms,
    })?;

    if as_json {
        let canonical = canonical_bytes(&report)?;
        println!("{}", String::from_utf8(canonical)?);
    } else {
        print_human_resume_report(&report);
    }

    if matches!(report.status.as_str(), "completed" | "waiting") {
        Ok(())
    } else {
        Err(report
            .error
            .unwrap_or_else(|| format!("resume ended with status {:?}", report.status))
            .into())
    }
}

fn print_human_resume_report(report: &ResumeReport) {
    println!("Run:        {}", report.run_id);
    println!("Plan ID:    {}", report.plan_id);
    println!("Status:     {}", report.status);
    println!("Re-executed: {}", report.re_executed);
    if !report.reconciled_effects.is_empty() {
        println!("Reconciled: {}", report.reconciled_effects.join(", "));
    }
    if !report.unknown_effects.is_empty() {
        println!("Unknown effects: {}", report.unknown_effects.join(", "));
    }
    if !report.parked_waits.is_empty() {
        println!("Parked waits ({}):", report.parked_waits.len());
        for w in &report.parked_waits {
            println!("  - {} (state={})", w.wait_id, w.state);
        }
    }
    if let Some(claim) = &report.active_claim {
        println!(
            "Active claim: owner={} fence={} logical_expires_at={}",
            claim.owner, claim.fence, claim.logical_expires_at
        );
    }
    if let Some(res) = &report.result {
        println!(
            "Result:     {}",
            serde_json::to_string(res).unwrap_or_default()
        );
    }
    if let Some(err) = &report.error {
        println!("Detail:     {err}");
    }
}

/// Core reusable durable resume engine shared by `telic resume` and `telic backlog`.
///
/// # Errors
///
/// Returns an error on missing store/run, manifest compilation error, or storage failure.
#[allow(clippy::too_many_lines)]
pub fn resume_run(opts: &ResumeOptions) -> Result<ResumeReport, Box<dyn std::error::Error>> {
    if !opts.store_path.is_file() {
        return Err(format!(
            "durable sqlite store does not exist: {}",
            opts.store_path.display()
        )
        .into());
    }
    let domain = detect_sqlite_domain(&opts.store_path, opts.domain.as_deref());
    let mut reconciled_effects: Vec<String> = Vec::new();

    // Phase 1: Inspect persisted Run current, waits, and effects read-only.
    let (observed_revision, mut current, waits, effects) =
        read_run_snapshot(&opts.store_path, &domain, &opts.run_id)?;

    // Check for persisted Unknown effects FIRST before any resume attempt.
    let unknown_intent_ids: Vec<String> = effects
        .iter()
        .filter(|e| e.state == OutboxState::Unknown)
        .map(|e| e.intent_id.clone())
        .collect();

    if !unknown_intent_ids.is_empty() {
        if !opts.reconcile {
            return Ok(ResumeReport {
                run_id: opts.run_id.clone(),
                plan_id: current.plan_id,
                status: "reconciliation_required".to_owned(),
                re_executed: false,
                result: None,
                parked_waits: Vec::new(),
                unknown_effects: unknown_intent_ids.clone(),
                reconciled_effects,
                active_claim: None,
                diagnostic_artifact: None,
                error: Some(format!(
                    "refusing blind replay while {} effect(s) remain Unknown ({}); pass --reconcile to observe and settle",
                    unknown_intent_ids.len(),
                    unknown_intent_ids.join(", ")
                )),
            });
        }

        let compiled = compile_required_manifest(opts, "reconciling Unknown effects")?;
        let (settled, still_unknown) =
            reconcile_unknown_effects(&opts.store_path, &domain, &opts.run_id, &compiled)?;
        reconciled_effects = settled;
        if !still_unknown.is_empty() {
            return Ok(ResumeReport {
                run_id: opts.run_id.clone(),
                plan_id: current.plan_id,
                status: "reconciliation_required".to_owned(),
                re_executed: !reconciled_effects.is_empty(),
                result: None,
                parked_waits: Vec::new(),
                unknown_effects: still_unknown.clone(),
                reconciled_effects,
                active_claim: None,
                diagnostic_artifact: None,
                error: Some(format!(
                    "provider reported StillUnknown for effect(s): {}",
                    still_unknown.join(", ")
                )),
            });
        }

        // Re-read snapshot after settling unknown effects.
        let (_, updated, _, _) = read_run_snapshot(&opts.store_path, &domain, &opts.run_id)?;
        current = updated;
    }

    // Phase 2: Handle terminal, waiting, running, and ready states honestly.
    match current.continuation_status {
        ContinuationStatus::Completed => {
            let result = read_optional_artifact(
                &opts.store_path,
                &domain,
                current.result.as_ref(),
                &observed_revision,
            );
            Ok(ResumeReport {
                run_id: opts.run_id.clone(),
                plan_id: current.plan_id,
                status: "completed".to_owned(),
                re_executed: !reconciled_effects.is_empty(),
                result,
                parked_waits: Vec::new(),
                unknown_effects: Vec::new(),
                reconciled_effects,
                active_claim: None,
                diagnostic_artifact: None,
                error: None,
            })
        }
        ContinuationStatus::Failed => {
            let (err_msg, diag) = decode_run_failure(
                &opts.store_path,
                &domain,
                &current.execution_status,
                &observed_revision,
            );
            Ok(ResumeReport {
                run_id: opts.run_id.clone(),
                plan_id: current.plan_id,
                status: "failed".to_owned(),
                re_executed: !reconciled_effects.is_empty(),
                result: None,
                parked_waits: Vec::new(),
                unknown_effects: Vec::new(),
                reconciled_effects,
                active_claim: None,
                diagnostic_artifact: diag,
                error: Some(err_msg),
            })
        }
        ContinuationStatus::Cancelled => {
            let diag = match &current.execution_status {
                RunExecutionStatus::Cancelled { reason } => read_optional_artifact(
                    &opts.store_path,
                    &domain,
                    Some(reason),
                    &observed_revision,
                ),
                _ => None,
            };
            Ok(ResumeReport {
                run_id: opts.run_id.clone(),
                plan_id: current.plan_id,
                status: "cancelled".to_owned(),
                re_executed: !reconciled_effects.is_empty(),
                result: None,
                parked_waits: Vec::new(),
                unknown_effects: Vec::new(),
                reconciled_effects,
                active_claim: None,
                diagnostic_artifact: diag,
                error: Some("run was cancelled".to_owned()),
            })
        }
        ContinuationStatus::Waiting => {
            let wait_sources = load_wait_sources(&opts.store_path, &domain);
            let parked_waits: Vec<ParkedWaitInfo> = waits
                .into_iter()
                .filter(|w| w.state == WaitState::Pending)
                .map(|w| {
                    let source = wait_sources.get(&w.wait_id).cloned();
                    ParkedWaitInfo {
                        wait_id: w.wait_id,
                        state: format!("{:?}", w.state).to_ascii_lowercase(),
                        source,
                    }
                })
                .collect();
            Ok(ResumeReport {
                run_id: opts.run_id.clone(),
                plan_id: current.plan_id,
                status: "waiting".to_owned(),
                re_executed: !reconciled_effects.is_empty(),
                result: None,
                parked_waits,
                unknown_effects: Vec::new(),
                reconciled_effects,
                active_claim: None,
                diagnostic_artifact: None,
                error: None,
            })
        }
        ContinuationStatus::Running => {
            let claim_info = load_active_claim_info(&opts.store_path, &domain, &opts.run_id);
            if !opts.takeover {
                let detail = claim_info.as_ref().map_or_else(
                    || {
                        format!(
                            "run {} is persisted as Running (fence={}); pass --takeover after lease expiry to take over",
                            opts.run_id, current.execution_fence
                        )
                    },
                    |c| {
                        format!(
                            "run {} is Running under owner {:?} (fence={}, logical_expires_at={}); refusing to silently steal lease — pass --takeover after expiry",
                            opts.run_id, c.owner, c.fence, c.logical_expires_at
                        )
                    },
                );
                return Ok(ResumeReport {
                    run_id: opts.run_id.clone(),
                    plan_id: current.plan_id,
                    status: "running_claimed".to_owned(),
                    re_executed: false,
                    result: None,
                    parked_waits: Vec::new(),
                    unknown_effects: Vec::new(),
                    reconciled_effects,
                    active_claim: claim_info,
                    diagnostic_artifact: None,
                    error: Some(detail),
                });
            }

            let compiled = compile_required_manifest(opts, "taking over Running run")?;
            drive_resume_or_takeover(
                opts,
                &domain,
                &compiled,
                Some(current.execution_fence),
                reconciled_effects,
            )
        }
        ContinuationStatus::Ready => {
            let compiled = compile_required_manifest(opts, "resuming Ready run")?;
            drive_resume_or_takeover(opts, &domain, &compiled, None, reconciled_effects)
        }
    }
}

#[allow(clippy::too_many_lines)]
fn drive_resume_or_takeover(
    opts: &ResumeOptions,
    domain: &str,
    compiled: &CompiledManifest,
    takeover_fence: Option<u64>,
    reconciled_effects: Vec<String>,
) -> Result<ResumeReport, Box<dyn std::error::Error>> {
    let ledger = DispatchLedger::new();
    let router = build_builtin_router(compiled, &ledger)?;
    let admission = ExecutionBindingAdmission::admit(router, compiled.binding.clone())?;

    let mut clock = open_manifest_clock(&opts.store_path)?;
    let scope = execution_clock_scope(&opts.run_id)?;
    let obs = clock.observe(&scope)?;
    let execution = ExecutionClaimRequest {
        owner: opts.owner.clone(),
        clock: obs.reference(),
        ttl: opts.lease_ms,
    };

    let store = SqliteStore::open(&opts.store_path, domain)?;
    let mut control = DurableRuntimeControl::open(store, admission, clock)?;
    let command = if let Some(expected_fence) = takeover_fence {
        DurableCommand::TakeoverRun {
            control_version: DURABLE_CONTROL_VERSION.to_owned(),
            run_id: opts.run_id.clone(),
            expected_fence,
            execution,
        }
    } else {
        DurableCommand::ResumeRun {
            control_version: DURABLE_CONTROL_VERSION.to_owned(),
            run_id: opts.run_id.clone(),
            execution,
        }
    };

    let submit_res = control.submit(command);
    let (store_after, _) = control.into_parts();
    drop(store_after);

    let (post_rev, post_current, post_waits, post_effects) =
        read_run_snapshot(&opts.store_path, domain, &opts.run_id)?;

    match submit_res {
        Ok(DurableResponse::RunBoundary { boundary }) => match boundary {
            DurableBoundary::Completed { result } => Ok(ResumeReport {
                run_id: opts.run_id.clone(),
                plan_id: post_current.plan_id,
                status: "completed".to_owned(),
                re_executed: true,
                result: Some(result.value),
                parked_waits: Vec::new(),
                unknown_effects: Vec::new(),
                reconciled_effects,
                active_claim: None,
                diagnostic_artifact: None,
                error: None,
            }),
            DurableBoundary::Suspended { .. } => {
                let wait_sources = load_wait_sources(&opts.store_path, domain);
                let parked_waits = post_waits
                    .into_iter()
                    .filter(|w| w.state == WaitState::Pending)
                    .map(|w| ParkedWaitInfo {
                        source: wait_sources.get(&w.wait_id).cloned(),
                        wait_id: w.wait_id,
                        state: format!("{:?}", w.state).to_ascii_lowercase(),
                    })
                    .collect();
                Ok(ResumeReport {
                    run_id: opts.run_id.clone(),
                    plan_id: post_current.plan_id,
                    status: "waiting".to_owned(),
                    re_executed: true,
                    result: None,
                    parked_waits,
                    unknown_effects: Vec::new(),
                    reconciled_effects,
                    active_claim: None,
                    diagnostic_artifact: None,
                    error: None,
                })
            }
            DurableBoundary::ReconciliationRequired { intent_id } => {
                let mut unknowns: Vec<String> = post_effects
                    .into_iter()
                    .filter(|e| e.state == OutboxState::Unknown)
                    .map(|e| e.intent_id)
                    .collect();
                if !unknowns.contains(&intent_id) {
                    unknowns.push(intent_id);
                }
                Ok(ResumeReport {
                    run_id: opts.run_id.clone(),
                    plan_id: post_current.plan_id,
                    status: "reconciliation_required".to_owned(),
                    re_executed: true,
                    result: None,
                    parked_waits: Vec::new(),
                    unknown_effects: unknowns.clone(),
                    reconciled_effects,
                    active_claim: None,
                    diagnostic_artifact: None,
                    error: Some(format!(
                        "effect(s) entered Unknown state and require --reconcile: {}",
                        unknowns.join(", ")
                    )),
                })
            }
            DurableBoundary::CulminationInconclusive {
                verdict,
                code,
                reason,
                ..
            } => {
                let diag =
                    read_optional_artifact(&opts.store_path, domain, Some(&verdict), &post_rev);
                Ok(ResumeReport {
                    run_id: opts.run_id.clone(),
                    plan_id: post_current.plan_id,
                    status: "inconclusive".to_owned(),
                    re_executed: true,
                    result: None,
                    parked_waits: Vec::new(),
                    unknown_effects: Vec::new(),
                    reconciled_effects,
                    active_claim: None,
                    diagnostic_artifact: diag,
                    error: Some(format!("{code}: {reason}")),
                })
            }
            DurableBoundary::Failed { failure } => {
                let diag = read_optional_artifact(
                    &opts.store_path,
                    domain,
                    Some(&failure.detail),
                    &post_rev,
                );
                Ok(ResumeReport {
                    run_id: opts.run_id.clone(),
                    plan_id: post_current.plan_id,
                    status: "failed".to_owned(),
                    re_executed: true,
                    result: None,
                    parked_waits: Vec::new(),
                    unknown_effects: Vec::new(),
                    reconciled_effects,
                    active_claim: None,
                    diagnostic_artifact: diag,
                    error: Some(format!("{:?} ({})", failure.class, failure.code)),
                })
            }
            other => Ok(ResumeReport {
                run_id: opts.run_id.clone(),
                plan_id: post_current.plan_id,
                status: "failed".to_owned(),
                re_executed: true,
                result: None,
                parked_waits: Vec::new(),
                unknown_effects: Vec::new(),
                reconciled_effects,
                active_claim: None,
                diagnostic_artifact: None,
                error: Some(format!("unexpected durable boundary: {other:?}")),
            }),
        },
        Ok(other) => Err(format!("unexpected durable response: {other:?}").into()),
        Err(telic_durable::DurableError::Busy { owner, fence, .. }) => {
            let claim_info = load_active_claim_info(&opts.store_path, domain, &opts.run_id);
            Ok(ResumeReport {
                run_id: opts.run_id.clone(),
                plan_id: post_current.plan_id,
                status: "running_claimed".to_owned(),
                re_executed: false,
                result: None,
                parked_waits: Vec::new(),
                unknown_effects: Vec::new(),
                reconciled_effects,
                active_claim: claim_info,
                diagnostic_artifact: None,
                error: Some(format!(
                    "execution claim held by owner {owner:?} (fence={fence}) has not expired yet"
                )),
            })
        }
        Err(err) => Err(err.into()),
    }
}

#[allow(clippy::too_many_lines)]
fn reconcile_unknown_effects(
    store_path: &Path,
    domain: &str,
    run_id: &str,
    compiled: &CompiledManifest,
) -> Result<(Vec<String>, Vec<String>), Box<dyn std::error::Error>> {
    let mut audit_store = SqliteStore::open_read_only(store_path, domain)?;
    let Some(audit) = audit_store.load_full_audit()? else {
        return Err("durable store is not initialized".into());
    };
    let machine = telic_core::Machine::restore(audit.state.machine)?;
    let unknown_dispatches: Vec<telic_durable::EffectDispatch> = audit
        .state
        .outbox
        .values()
        .filter(|d| d.run_id == run_id && d.state == OutboxState::Unknown)
        .cloned()
        .collect();
    drop(audit_store);

    let ledger = DispatchLedger::new();
    let mut observe_router = build_builtin_router(compiled, &ledger)?;

    let mut settled = Vec::new();
    let mut still_unknown = Vec::new();

    for dispatch in unknown_dispatches {
        let Some(claim_owner) = dispatch.claim_owner.clone() else {
            still_unknown.push(dispatch.intent_id);
            continue;
        };
        let input_val = machine
            .artifact(&dispatch.input)
            .and_then(|rec| decode_strict_json_value(&rec.bytes).ok())
            .unwrap_or_else(|| json!({}));
        let attempt =
            EffectProviderAttempt::new(&dispatch.intent_id, &claim_owner, dispatch.claim_epoch)?;

        let resp = observe_router.invoke_bound(
            &compiled.binding,
            &compiled.binding,
            PluginRequest::ReconcileEffect {
                operation: dispatch.operation.clone(),
                intent_id: dispatch.intent_id.clone(),
                attempt,
                decision: EffectReconciliationDecision::Observe,
                resolution_value: None,
                input: input_val,
            },
        )?;

        let PluginResponse::ReconciliationResult {
            resolution, value, ..
        } = resp
        else {
            still_unknown.push(dispatch.intent_id);
            continue;
        };

        if matches!(resolution, ReconciliationResolution::StillUnknown) {
            still_unknown.push(dispatch.intent_id);
            continue;
        }

        let resolution_id = format!(
            "reconcile:{}:{}",
            sha256_bytes(dispatch.intent_id.as_bytes())
                .chars()
                .take(16)
                .collect::<String>(),
            dispatch.claim_epoch
        );
        let provider_router = build_builtin_router(compiled, &DispatchLedger::new())?;
        let admission =
            ExecutionBindingAdmission::admit(provider_router, compiled.binding.clone())?;
        let write_store = SqliteStore::open(store_path, domain)?;
        let mut provider_ctrl = DurableProviderControl::open(write_store, admission)?;
        provider_ctrl.submit(DurableCommand::ResolveEffect {
            control_version: DURABLE_CONTROL_VERSION.to_owned(),
            resolution_id,
            run_id: dispatch.run_id,
            intent_id: dispatch.intent_id.clone(),
            execution_binding: dispatch.execution_binding,
            occurrence_binding: dispatch.occurrence_binding,
            claim_owner,
            claim_epoch: dispatch.claim_epoch,
            resolution,
            value: if matches!(resolution, ReconciliationResolution::ResolvedApplied) {
                value
            } else {
                None
            },
        })?;
        settled.push(dispatch.intent_id);
    }

    Ok((settled, still_unknown))
}

fn compile_required_manifest(
    opts: &ResumeOptions,
    action: &str,
) -> Result<CompiledManifest, Box<dyn std::error::Error>> {
    let manifest_path = opts.manifest.as_deref().ok_or_else(|| {
        format!(
            "{action} requires a manifest path (pass [manifest], --workflow <name>, or configure a workspace file)"
        )
    })?;
    for warning in lint_manifest_file(manifest_path)? {
        eprintln!("{warning}");
    }
    let mut compiled = compile_manifest(manifest_path, &opts.package_dirs)?;
    compiled.apply_workspace_env(&opts.workspace_env);
    Ok(compiled)
}

type RunSnapshotTuple = (
    String,
    telic_durable::DurableRunCurrent,
    Vec<telic_durable::DurableWaitSummary>,
    Vec<telic_durable::DurableEffectSummary>,
);

fn read_run_snapshot(
    store_path: &Path,
    domain: &str,
    run_id: &str,
) -> Result<RunSnapshotTuple, Box<dyn std::error::Error>> {
    let store = SqliteStore::open_read_only(store_path, domain)?;
    let mut control = DurableStoreControl::open(store)?;
    let current_resp = control.submit(DurableCommand::RunCurrent {
        control_version: DURABLE_CONTROL_VERSION.to_owned(),
        run_id: run_id.to_owned(),
        expected_revision: None,
    })?;
    let (observed_revision, current) = match current_resp {
        DurableResponse::RunCurrent {
            observed_revision,
            current,
            ..
        } => (observed_revision, current),
        other => return Err(format!("unexpected RunCurrent response: {other:?}").into()),
    };
    let Some(current) = current else {
        return Err(format!("run not found in store: {run_id}").into());
    };

    let wait_resp = control.submit(DurableCommand::RunWaitPage {
        control_version: DURABLE_CONTROL_VERSION.to_owned(),
        run_id: run_id.to_owned(),
        expected_revision: Some(observed_revision.clone()),
        cursor: None,
        limit: MAX_DURABLE_QUERY_PAGE_ITEMS,
        max_canonical_bytes: MAX_DURABLE_QUERY_PAGE_BYTES,
    })?;
    let waits = match wait_resp {
        DurableResponse::RunWaitPage { page, .. } => page.items,
        _ => Vec::new(),
    };

    let eff_resp = control.submit(DurableCommand::RunEffectPage {
        control_version: DURABLE_CONTROL_VERSION.to_owned(),
        run_id: run_id.to_owned(),
        expected_revision: Some(observed_revision.clone()),
        cursor: None,
        limit: MAX_DURABLE_QUERY_PAGE_ITEMS,
        max_canonical_bytes: MAX_DURABLE_QUERY_PAGE_BYTES,
    })?;
    let effects = match eff_resp {
        DurableResponse::RunEffectPage { page, .. } => page.items,
        _ => Vec::new(),
    };

    Ok((observed_revision, *current, waits, effects))
}

fn read_optional_artifact(
    store_path: &Path,
    domain: &str,
    art_ref: Option<&ArtifactRef>,
    revision: &str,
) -> Option<Value> {
    let art_ref = art_ref?;
    let store = SqliteStore::open_read_only(store_path, domain).ok()?;
    let mut control = DurableStoreControl::open(store).ok()?;
    let exact = control.read_artifact(art_ref, revision).ok()?;
    let record = exact.value?;
    decode_strict_json_value(&record.bytes).ok()
}

fn decode_run_failure(
    store_path: &Path,
    domain: &str,
    status: &RunExecutionStatus,
    revision: &str,
) -> (String, Option<Value>) {
    if let RunExecutionStatus::Failed { failure } = status {
        let diag = read_optional_artifact(store_path, domain, Some(&failure.detail), revision);
        (format!("{:?} ({})", failure.class, failure.code), diag)
    } else {
        ("run failed".to_owned(), None)
    }
}

fn load_wait_sources(store_path: &Path, domain: &str) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    let Ok(mut store) = SqliteStore::open_read_only(store_path, domain) else {
        return out;
    };
    let Ok(Some(audit)) = store.load_full_audit() else {
        return out;
    };
    for (wait_id, cond) in audit.state.waits {
        if let Ok(val) = serde_json::to_value(&cond.kind) {
            out.insert(wait_id, val);
        }
    }
    out
}

fn load_active_claim_info(
    store_path: &Path,
    domain: &str,
    run_id: &str,
) -> Option<ActiveClaimInfo> {
    let mut store = SqliteStore::open_read_only(store_path, domain).ok()?;
    let audit = store.load_full_audit().ok()??;
    let cont = audit.state.continuations.get(run_id)?;
    let claim = cont.execution_claim.as_ref()?;
    Some(ActiveClaimInfo {
        owner: claim.owner.clone(),
        fence: claim.fence,
        logical_expires_at: claim.logical_expires_at,
    })
}
