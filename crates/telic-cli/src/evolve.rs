//! First-class `telic evolve` CLI wrapping M4 `LiveEvolutionCommand` and
//! `DurableStoreControl::evolution` with zero duplicated reducer logic.
//!
//! Plumbing subcommands: `publish`, `register`, `relink`, `rollout`, `observe`,
//! `gate`, `pin`, `restart`.
//! Porcelain subcommands: `plan` (alias `diff`), `status`, `promote`, `rollback`.
//!
//! Exit codes:
//! - `0`: compatible / admitted
//! - `1`: blocked by `no-widening` or rollout gate policy ([`PolicyBlockedError`])
//! - `2`: usage, I/O, validation, or runtime error

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::json;
use telic_core::{
    ArtifactRecord, ArtifactRef, Definition, SealedPlan, artifact_ref, canonical_bytes, seal_plan,
    sha256_bytes,
};
use telic_directory_store::DirectoryStore;
use telic_durable::{
    DURABLE_CONTROL_VERSION, DurableCommand, DurableResponse, DurableStore, DurableStoreControl,
    EvolutionTemplateStatus, MAX_DURABLE_QUERY_PAGE_BYTES, MAX_DURABLE_QUERY_PAGE_ITEMS,
};
use telic_evolution::{
    EVOLUTION_CONTROL_VERSION, EvolutionCommand, EvolutionCommit, EvolutionPersistenceCommand,
    LIVE_EVOLUTION_CONTROL_VERSION, LiveEvolutionCommand, LiveEvolutionOutcome,
    LivePublicationCommand, NoEvolutionProviders, ObservationOutcome, PlanTemplate,
    ReferenceStrategy, RelinkViolation, RestartRequest, RolloutDecision, RolloutGate, RolloutMode,
    RolloutObservation, SubflowReference, analyze_relink,
};
use telic_manifest::{
    ResolvedWorkspace, WorkspaceEnv, WorkspaceOverrides, compile_manifest, parse_document_file,
    resolve_workspace,
};
use telic_runtime::decode_strict_json_value;
use telic_store_sqlite::SqliteStore;

use crate::resume::detect_sqlite_domain;

const REVIEW_EVIDENCE_KIND: &str = "user.evolution-review/1";
const OBSERVATION_EVIDENCE_KIND: &str = "user.evolution-observation/1";
const RESTART_INPUT_KIND: &str = "user.evolution-restart-input/1";
const RESTART_EVIDENCE_KIND: &str = "user.evolution-restart-evidence/1";

/// Sentinel error mapped by `main()` to CI exit code `1` (blocked by `no-widening` or gate policy).
#[derive(Debug)]
pub struct PolicyBlockedError(pub String);

impl fmt::Display for PolicyBlockedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PolicyBlockedError {}

#[derive(Debug, Clone)]
enum StoreBackend {
    Sqlite { path: PathBuf, domain: String },
    Dir { path: PathBuf },
}

#[derive(Debug, Clone)]
struct EvolveCommon {
    store: StoreBackend,
    evolution_id: String,
    command_id: Option<String>,
    as_json: bool,
    resolved: ResolvedWorkspace,
}

/// CLI entrypoint for `telic evolve <subcommand> ...`.
pub fn run_evolve_cli(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let subcommand = args.first().map(String::as_str).ok_or(
        "usage: telic evolve <publish|register|relink|rollout|observe|gate|pin|restart|plan|diff|status|promote|rollback> [options]",
    )?;
    if matches!(subcommand, "-h" | "--help") {
        print_evolve_help();
        return Ok(());
    }

    let rest = &args[1..];
    match subcommand {
        "publish" => cmd_publish(rest),
        "register" => cmd_register(rest),
        "relink" => cmd_relink(rest),
        "rollout" => cmd_rollout(rest),
        "observe" => cmd_observe(rest),
        "gate" => cmd_gate(rest),
        "pin" => cmd_pin(rest),
        "restart" => cmd_restart(rest),
        "plan" | "diff" => cmd_plan(rest),
        "status" => cmd_status(rest),
        "promote" => cmd_promote(rest),
        "rollback" => cmd_rollback(rest),
        other => Err(format!(
            "unknown evolve subcommand {other:?}; expected publish, register, relink, rollout, \
             observe, gate, pin, restart, plan, diff, status, promote, or rollback"
        )
        .into()),
    }
}

fn print_evolve_help() {
    println!(
        "\
usage: telic evolve <subcommand> [shared options] [subcommand options]

SHARED OPTIONS
  --store <sqlite:path|dir:path>   Durable store (auto-discovered from workspace when omitted)
  --evolution-id <id>              Evolution partition ID (default: workspace name or \"default\")
  --command-id <id>                Explicit idempotent command ID (auto-derived when omitted)
  --package-dir <dir>              Package search directory (repeatable)
  --domain <domain>                SQLite domain override (default: auto-detected)
  -C, --chdir <dir>                Starting directory for workspace discovery
  --workspace <path>               Explicit workspace configuration file
  --json                           Emit structured JSON output

PORCELAIN SUBCOMMANDS
  plan | diff   Read-only dry-run no-widening check (exit 0 compatible, 1 blocked, 2 error)
  status        Show template heads, active rollout weights, fallback plans, and Run counts
  promote       Publish & relink (or advance rollout) to Active or Canary basis points
  rollback      Safe future-only rollback to a template's fallback Plan

PLUMBING SUBCOMMANDS
  publish       Publish an immutable reusable definition revision
  register      Register a PlanTemplate with pinned or latest_compatible references
  relink        Publish a revision and atomically relink compatible dependents
  rollout       Set a template's future-selection RolloutDecision
  observe       Record a terminal RolloutObservation for a rollout decision
  gate          Evaluate and apply a deterministic promotion/rollback RolloutGate
  pin           Select and pin an exact occurrence to a Plan + ExecutionBinding
  restart       Authorize a replacement Run under a new exact Plan"
    );
}

#[derive(Default)]
struct ParsedFlags {
    overrides: WorkspaceOverrides,
    evolution_id: Option<String>,
    command_id: Option<String>,
    domain: Option<String>,
    as_json: bool,
    values: BTreeMap<String, Vec<String>>,
    positionals: Vec<String>,
}

impl ParsedFlags {
    fn single(&self, key: &str) -> Option<&str> {
        self.values
            .get(key)
            .and_then(|v| v.last())
            .map(String::as_str)
    }

    fn all(&self, key: &str) -> &[String] {
        self.values.get(key).map_or(&[], Vec::as_slice)
    }
}

fn parse_evolve_flags(
    args: &[String],
    allowed_value_flags: &[&str],
) -> Result<(EvolveCommon, ParsedFlags), Box<dyn std::error::Error>> {
    let mut parsed = ParsedFlags::default();
    let mut idx = 0_usize;

    while idx < args.len() {
        let arg = args[idx].as_str();
        match arg {
            "--store" => {
                idx += 1;
                parsed.overrides.store = Some(
                    args.get(idx)
                        .ok_or("--store requires sqlite:<path> or dir:<path>")?
                        .clone(),
                );
            }
            "--evolution-id" => {
                idx += 1;
                parsed.evolution_id = Some(
                    args.get(idx)
                        .ok_or("--evolution-id requires an identifier")?
                        .clone(),
                );
            }
            "--command-id" => {
                idx += 1;
                parsed.command_id = Some(
                    args.get(idx)
                        .ok_or("--command-id requires an identifier")?
                        .clone(),
                );
            }
            "--package-dir" => {
                idx += 1;
                parsed.overrides.package_dirs.push(PathBuf::from(
                    args.get(idx)
                        .ok_or("--package-dir requires a directory path")?,
                ));
            }
            "--domain" => {
                idx += 1;
                parsed.domain = Some(
                    args.get(idx)
                        .ok_or("--domain requires a domain name")?
                        .clone(),
                );
            }
            "-C" | "--chdir" => {
                idx += 1;
                parsed.overrides.chdir = Some(PathBuf::from(
                    args.get(idx)
                        .ok_or("-C/--chdir requires a directory path")?,
                ));
            }
            "--workspace" => {
                idx += 1;
                parsed.overrides.workspace = Some(PathBuf::from(
                    args.get(idx)
                        .ok_or("--workspace requires a workspace config path")?,
                ));
            }
            "--json" => parsed.as_json = true,
            flag if flag.starts_with('-') => {
                if allowed_value_flags.contains(&flag) {
                    idx += 1;
                    let val = args
                        .get(idx)
                        .ok_or_else(|| format!("{flag} requires a value"))?
                        .clone();
                    parsed.values.entry(flag.to_owned()).or_default().push(val);
                } else {
                    return Err(format!("unknown option {flag:?} for evolve").into());
                }
            }
            positional => parsed.positionals.push(positional.to_owned()),
        }
        idx += 1;
    }

    let env = WorkspaceEnv::from_process();
    let resolved = resolve_workspace(&parsed.overrides, &env)?;
    let store_spec = resolved.store.as_deref().ok_or(
        "evolve requires --store <sqlite:path|dir:path> (or a workspace configuration with a persistent store)",
    )?;
    let store = parse_store_backend(store_spec, parsed.domain.as_deref())?;
    let evolution_id = parsed
        .evolution_id
        .clone()
        .or_else(|| resolved.workspace_name.clone())
        .unwrap_or_else(|| "default".to_owned());

    let common = EvolveCommon {
        store,
        evolution_id,
        command_id: parsed.command_id.clone(),
        as_json: parsed.as_json,
        resolved,
    };
    Ok((common, parsed))
}

fn parse_store_backend(
    store_spec: &str,
    explicit_domain: Option<&str>,
) -> Result<StoreBackend, Box<dyn std::error::Error>> {
    if store_spec == "memory" {
        return Err("evolve requires a persistent sqlite:<path> or dir:<path> store".into());
    }
    if let Some(rest) = store_spec
        .strip_prefix("dir:")
        .or_else(|| store_spec.strip_prefix("directory:"))
    {
        return Ok(StoreBackend::Dir {
            path: PathBuf::from(rest),
        });
    }
    let sqlite_path = store_spec
        .strip_prefix("sqlite:")
        .map_or_else(|| PathBuf::from(store_spec), PathBuf::from);
    let domain = detect_sqlite_domain(&sqlite_path, explicit_domain);
    Ok(StoreBackend::Sqlite {
        path: sqlite_path,
        domain,
    })
}

fn commit_evolution_command(
    store: &StoreBackend,
    evolution_id: &str,
    command: LiveEvolutionCommand,
) -> Result<EvolutionCommit, Box<dyn std::error::Error>> {
    let persistence = EvolutionPersistenceCommand::new(evolution_id, command)?;
    match store {
        StoreBackend::Sqlite { path, domain } => {
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)?;
            }
            let mut sqlite = SqliteStore::open(path, domain)?;
            let mut control = if sqlite.load_head()?.is_some() {
                DurableStoreControl::open(sqlite)?
            } else {
                DurableStoreControl::initialize(sqlite)?
            };
            let mut providers = NoEvolutionProviders;
            Ok(control.evolution(&mut providers).commit(&persistence)?)
        }
        StoreBackend::Dir { path } => {
            fs::create_dir_all(path)?;
            let mut dir_store = DirectoryStore::open(path)?;
            let mut control = if dir_store.load_head()?.is_some() {
                DurableStoreControl::open(dir_store)?
            } else {
                DurableStoreControl::initialize(dir_store)?
            };
            let mut providers = NoEvolutionProviders;
            Ok(control.evolution(&mut providers).commit(&persistence)?)
        }
    }
}

type PartitionStatusTuple = (
    String,
    Vec<EvolutionTemplateStatus>,
    BTreeMap<String, usize>,
);

fn read_partition_templates_and_runs(
    store: &StoreBackend,
    evolution_id: &str,
) -> Result<PartitionStatusTuple, Box<dyn std::error::Error>> {
    match store {
        StoreBackend::Sqlite { path, domain } => {
            if !path.is_file() {
                return Err(format!("store does not exist: {}", path.display()).into());
            }
            let sqlite = SqliteStore::open_read_only(path, domain)?;
            let mut control = DurableStoreControl::open(sqlite)?;
            read_status_from_control(&mut control, evolution_id)
        }
        StoreBackend::Dir { path } => {
            if !path.exists() {
                return Err(format!("store does not exist: {}", path.display()).into());
            }
            let dir_store = DirectoryStore::open_read_only(path)?;
            let mut control = DurableStoreControl::open(dir_store)?;
            read_status_from_control(&mut control, evolution_id)
        }
    }
}

fn read_status_from_control<S: DurableStore>(
    control: &mut DurableStoreControl<S>,
    evolution_id: &str,
) -> Result<PartitionStatusTuple, Box<dyn std::error::Error>> {
    let mut providers = NoEvolutionProviders;
    let templates_read = control
        .evolution(&mut providers)
        .read_partition_templates(evolution_id, None)?;
    let observed_revision = templates_read.observed_revision;
    let templates = templates_read.value.unwrap_or_default();

    let mut runs_by_plan: BTreeMap<String, usize> = BTreeMap::new();
    let mut cursor = None;
    loop {
        let resp = control.submit(DurableCommand::RunIndexPage {
            control_version: DURABLE_CONTROL_VERSION.to_owned(),
            expected_revision: Some(observed_revision.clone()),
            cursor,
            limit: MAX_DURABLE_QUERY_PAGE_ITEMS,
            max_canonical_bytes: MAX_DURABLE_QUERY_PAGE_BYTES,
        })?;
        let DurableResponse::RunIndexPage { page } = resp else {
            break;
        };
        for item in &page.items {
            if let Ok(DurableResponse::RunCurrent {
                current: Some(cur), ..
            }) = control.submit(DurableCommand::RunCurrent {
                control_version: DURABLE_CONTROL_VERSION.to_owned(),
                run_id: item.run_id.clone(),
                expected_revision: Some(observed_revision.clone()),
            }) {
                *runs_by_plan.entry(cur.plan_id).or_insert(0) += 1;
            }
        }
        if page.next_cursor.is_none() {
            break;
        }
        cursor = page.next_cursor;
    }

    Ok((observed_revision, templates, runs_by_plan))
}

// ---------------------------------------------------------------------------
// Plumbing subcommands
// ---------------------------------------------------------------------------

fn cmd_publish(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let (common, flags) = parse_evolve_flags(
        args,
        &[
            "--definition",
            "--manifest",
            "--definition-id",
            "--logical-ref",
            "--references",
        ],
    )?;
    let definition = load_definition_from_flags(&common, &flags)?;
    let logical_ref = flags
        .single("--logical-ref")
        .unwrap_or(&definition.id)
        .to_owned();
    let references = load_optional_references(flags.single("--references"), &common)?;
    let command_id = derive_command_id(
        common.command_id.as_deref(),
        "publish",
        &(&logical_ref, &definition, &references),
    )?;
    let cmd = LiveEvolutionCommand::PublishDefinition {
        control_version: LIVE_EVOLUTION_CONTROL_VERSION.to_owned(),
        command_id,
        logical_ref,
        definition,
        references,
    };
    let commit = commit_evolution_command(&common.store, &common.evolution_id, cmd)?;
    emit_commit(&commit, common.as_json)
}

fn cmd_register(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let (common, flags) = parse_evolve_flags(
        args,
        &["--template", "--manifest", "--template-id", "--ref"],
    )?;
    let template = if let Some(tpl_path) = flags.single("--template") {
        let resolved = resolve_path(&common.resolved, tpl_path);
        let raw = parse_document_file(&resolved)?;
        serde_json::from_value::<PlanTemplate>(raw)?
    } else {
        let manifest_path = flags
            .single("--manifest")
            .map(|p| resolve_path(&common.resolved, p))
            .or_else(|| common.resolved.manifest.clone())
            .ok_or("evolve register requires --template <file> or --manifest <telic.yaml>")?;
        let compiled = compile_manifest(&manifest_path, &common.resolved.package_dirs)?;
        let template_id = flags
            .single("--template-id")
            .unwrap_or(&compiled.sealed_plan.candidate.name)
            .to_owned();
        build_template_from_manifest(
            template_id,
            compiled.sealed_plan.candidate,
            flags.all("--ref"),
        )?
    };

    let command_id = derive_command_id(common.command_id.as_deref(), "register", &template)?;
    let cmd = LiveEvolutionCommand::RegisterTemplate {
        control_version: LIVE_EVOLUTION_CONTROL_VERSION.to_owned(),
        command_id,
        template,
    };
    let commit = commit_evolution_command(&common.store, &common.evolution_id, cmd)?;
    emit_commit(&commit, common.as_json)
}

fn cmd_relink(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let (common, flags) = parse_evolve_flags(
        args,
        &[
            "--definition",
            "--manifest",
            "--definition-id",
            "--logical-ref",
            "--references",
            "--mode",
            "--evidence",
        ],
    )?;
    let definition = load_definition_from_flags(&common, &flags)?;
    let logical_ref = flags
        .single("--logical-ref")
        .unwrap_or(&definition.id)
        .to_owned();
    let references = load_optional_references(flags.single("--references"), &common)?;
    let mode = parse_rollout_mode(flags.single("--mode").unwrap_or("active"))?;
    let evidence = build_evidence_record(
        REVIEW_EVIDENCE_KIND,
        flags.single("--evidence"),
        &(&logical_ref, &definition, &mode),
    )?;
    let publication = LivePublicationCommand {
        logical_ref,
        definition,
        references,
        evidence,
        mode,
    };
    let command_id = derive_command_id(common.command_id.as_deref(), "relink", &publication)?;
    let cmd = LiveEvolutionCommand::PublishAndRelink {
        control_version: LIVE_EVOLUTION_CONTROL_VERSION.to_owned(),
        command_id,
        publication,
    };
    let commit = commit_evolution_command(&common.store, &common.evolution_id, cmd)?;
    emit_commit(&commit, common.as_json)?;

    if let LiveEvolutionOutcome::PublicationApplied { ref receipt } = commit.receipt.outcome {
        let blocked: Vec<String> = receipt
            .updates
            .iter()
            .filter(|u| !u.advanced)
            .map(|u| {
                format!(
                    "{} (retained plan {})",
                    u.template_id,
                    short_id(&u.current_plan_id)
                )
            })
            .collect();
        if !blocked.is_empty() {
            return Err(Box::new(PolicyBlockedError(format!(
                "relink blocked by no-widening policy: {}",
                blocked.join("; ")
            ))));
        }
    }
    Ok(())
}

fn cmd_rollout(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let (common, flags) = parse_evolve_flags(
        args,
        &[
            "--template-id",
            "--decision-id",
            "--target-plan",
            "--fallback-plan",
            "--mode",
            "--canary-bps",
        ],
    )?;
    let template_id = flags
        .single("--template-id")
        .ok_or("evolve rollout requires --template-id <id>")?
        .to_owned();
    let mode = if let Some(bps_str) = flags.single("--canary-bps") {
        let bps = parse_bps(bps_str)?;
        RolloutMode::Canary { basis_points: bps }
    } else {
        parse_rollout_mode(
            flags
                .single("--mode")
                .ok_or("evolve rollout requires --mode or --canary-bps")?,
        )?
    };

    let current_status = find_template_status(&common.store, &common.evolution_id, &template_id)?;
    let target_plan = flags
        .single("--target-plan")
        .map(ToOwned::to_owned)
        .or_else(|| {
            current_status
                .as_ref()
                .and_then(|s| s.rollout.as_ref().map(|r| r.target_plan.clone()))
                .or_else(|| current_status.as_ref().map(|s| s.linked_plan_id.clone()))
        })
        .ok_or("evolve rollout could not determine --target-plan")?;
    let fallback_plan = flags
        .single("--fallback-plan")
        .map(ToOwned::to_owned)
        .or_else(|| {
            current_status
                .as_ref()
                .and_then(|s| s.rollout.as_ref().map(|r| r.fallback_plan.clone()))
                .or_else(|| current_status.as_ref().map(|s| s.linked_plan_id.clone()))
        })
        .ok_or("evolve rollout could not determine --fallback-plan")?;
    let decision_id = match flags.single("--decision-id") {
        Some(id) => id.to_owned(),
        None => derive_command_id(
            None,
            "decision",
            &(&template_id, &fallback_plan, &target_plan, &mode),
        )?,
    };
    let decision = RolloutDecision {
        decision_id,
        fallback_plan,
        target_plan,
        mode,
    };
    let command_id = derive_command_id(
        common.command_id.as_deref(),
        "rollout",
        &(&template_id, &decision),
    )?;
    let cmd = LiveEvolutionCommand::Apply {
        control_version: LIVE_EVOLUTION_CONTROL_VERSION.to_owned(),
        command_id: command_id.clone(),
        template_id,
        command: Box::new(EvolutionCommand::SetRollout {
            control_version: EVOLUTION_CONTROL_VERSION.to_owned(),
            command_id,
            decision,
        }),
    };
    let commit = commit_evolution_command(&common.store, &common.evolution_id, cmd)?;
    emit_commit(&commit, common.as_json)
}

fn cmd_observe(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let (common, flags) = parse_evolve_flags(
        args,
        &[
            "--template-id",
            "--observation-id",
            "--decision-id",
            "--occurrence-id",
            "--plan-id",
            "--outcome",
            "--evidence",
        ],
    )?;
    let template_id = flags
        .single("--template-id")
        .ok_or("evolve observe requires --template-id <id>")?
        .to_owned();
    let occurrence_id = flags
        .single("--occurrence-id")
        .ok_or("evolve observe requires --occurrence-id <id>")?
        .to_owned();
    let outcome = match flags
        .single("--outcome")
        .ok_or("evolve observe requires --outcome <succeeded|failed>")?
    {
        "succeeded" => ObservationOutcome::Succeeded,
        "failed" => ObservationOutcome::Failed,
        other => {
            return Err(
                format!("invalid --outcome {other:?}; expected succeeded or failed").into(),
            );
        }
    };

    let current_status = find_template_status(&common.store, &common.evolution_id, &template_id)?;
    let decision_id = flags
        .single("--decision-id")
        .map(ToOwned::to_owned)
        .or_else(|| {
            current_status
                .as_ref()
                .and_then(|s| s.rollout.as_ref().map(|r| r.decision_id.clone()))
        })
        .ok_or("evolve observe requires --decision-id (or an active template rollout)")?;
    let plan_id = flags
        .single("--plan-id")
        .map(ToOwned::to_owned)
        .or_else(|| {
            current_status
                .as_ref()
                .and_then(|s| s.rollout.as_ref().map(|r| r.target_plan.clone()))
        })
        .ok_or("evolve observe requires --plan-id (or an active template rollout)")?;
    let observation_id = match flags.single("--observation-id") {
        Some(id) => id.to_owned(),
        None => derive_command_id(None, "obs", &(&decision_id, &occurrence_id, &outcome))?,
    };
    let evidence = build_evidence_record(
        OBSERVATION_EVIDENCE_KIND,
        flags.single("--evidence"),
        &(&observation_id, &occurrence_id, &outcome),
    )?
    .reference;
    let observation = RolloutObservation {
        observation_id,
        decision_id,
        occurrence_id,
        plan_id,
        outcome,
        evidence,
    };
    let command_id = derive_command_id(
        common.command_id.as_deref(),
        "observe",
        &(&template_id, &observation),
    )?;
    let cmd = LiveEvolutionCommand::Apply {
        control_version: LIVE_EVOLUTION_CONTROL_VERSION.to_owned(),
        command_id: command_id.clone(),
        template_id,
        command: Box::new(EvolutionCommand::Observe {
            control_version: EVOLUTION_CONTROL_VERSION.to_owned(),
            command_id,
            observation,
        }),
    };
    let commit = commit_evolution_command(&common.store, &common.evolution_id, cmd)?;
    emit_commit(&commit, common.as_json)
}

fn cmd_gate(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let (common, flags) = parse_evolve_flags(
        args,
        &[
            "--template-id",
            "--gate-id",
            "--decision-id",
            "--next-decision-id",
            "--min-target-observations",
            "--max-target-failures",
            "--min-equivalent-shadows",
            "--max-inequivalent-shadows",
        ],
    )?;
    let template_id = flags
        .single("--template-id")
        .ok_or("evolve gate requires --template-id <id>")?
        .to_owned();
    let current_status = find_template_status(&common.store, &common.evolution_id, &template_id)?;
    let decision_id = flags
        .single("--decision-id")
        .map(ToOwned::to_owned)
        .or_else(|| {
            current_status
                .as_ref()
                .and_then(|s| s.rollout.as_ref().map(|r| r.decision_id.clone()))
        })
        .ok_or("evolve gate requires --decision-id (or an active template rollout)")?;

    let min_target_observations = parse_u64_flag(
        flags.single("--min-target-observations"),
        1,
        "--min-target-observations",
    )?;
    let max_target_failures = parse_u64_flag(
        flags.single("--max-target-failures"),
        0,
        "--max-target-failures",
    )?;
    let min_equivalent_shadows = parse_u64_flag(
        flags.single("--min-equivalent-shadows"),
        0,
        "--min-equivalent-shadows",
    )?;
    let max_inequivalent_shadows = parse_u64_flag(
        flags.single("--max-inequivalent-shadows"),
        0,
        "--max-inequivalent-shadows",
    )?;

    let gate_id = match flags.single("--gate-id") {
        Some(id) => id.to_owned(),
        None => derive_command_id(None, "gate", &(&template_id, &decision_id))?,
    };
    let next_decision_id = match flags.single("--next-decision-id") {
        Some(id) => id.to_owned(),
        None => derive_command_id(None, "next-decision", &(&template_id, &gate_id))?,
    };
    let gate = RolloutGate {
        gate_id,
        decision_id,
        min_target_observations,
        max_target_failures,
        min_equivalent_shadows,
        max_inequivalent_shadows,
    };
    let command_id = derive_command_id(
        common.command_id.as_deref(),
        "gate",
        &(&template_id, &gate, &next_decision_id),
    )?;
    let cmd = LiveEvolutionCommand::Apply {
        control_version: LIVE_EVOLUTION_CONTROL_VERSION.to_owned(),
        command_id: command_id.clone(),
        template_id,
        command: Box::new(EvolutionCommand::ApplyGate {
            control_version: EVOLUTION_CONTROL_VERSION.to_owned(),
            command_id,
            gate,
            next_decision_id,
        }),
    };
    let commit = commit_evolution_command(&common.store, &common.evolution_id, cmd)?;
    emit_commit(&commit, common.as_json)
}

fn cmd_pin(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let (common, flags) = parse_evolve_flags(
        args,
        &[
            "--template-id",
            "--occurrence-id",
            "--selection-id",
            "--execution-binding",
            "--manifest",
        ],
    )?;
    let template_id = flags
        .single("--template-id")
        .ok_or("evolve pin requires --template-id <id>")?
        .to_owned();
    let occurrence_id = flags
        .single("--occurrence-id")
        .ok_or("evolve pin requires --occurrence-id <id>")?
        .to_owned();
    let selection_id = flags
        .single("--selection-id")
        .unwrap_or(&occurrence_id)
        .to_owned();

    let execution_binding: ArtifactRef =
        if let Some(raw_binding) = flags.single("--execution-binding") {
            let p = resolve_path(&common.resolved, raw_binding);
            let val = if p.is_file() {
                parse_document_file(&p)?
            } else {
                decode_strict_json_value(raw_binding.as_bytes())?
            };
            serde_json::from_value(val)?
        } else {
            let manifest_path = flags
            .single("--manifest")
            .map(|p| resolve_path(&common.resolved, p))
            .or_else(|| common.resolved.manifest.clone())
            .ok_or(
                "evolve pin requires --execution-binding <json|file> or --manifest <telic.yaml>",
            )?;
            let compiled = compile_manifest(&manifest_path, &common.resolved.package_dirs)?;
            compiled.binding.artifact_ref()?
        };

    let command_id = derive_command_id(
        common.command_id.as_deref(),
        "pin",
        &(
            &template_id,
            &occurrence_id,
            &selection_id,
            &execution_binding,
        ),
    )?;
    let cmd = LiveEvolutionCommand::Apply {
        control_version: LIVE_EVOLUTION_CONTROL_VERSION.to_owned(),
        command_id: command_id.clone(),
        template_id,
        command: Box::new(EvolutionCommand::SelectOccurrence {
            control_version: EVOLUTION_CONTROL_VERSION.to_owned(),
            command_id,
            occurrence_id,
            selection_id,
            execution_binding,
        }),
    };
    let commit = commit_evolution_command(&common.store, &common.evolution_id, cmd)?;
    emit_commit(&commit, common.as_json)
}

fn cmd_restart(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let (common, flags) = parse_evolve_flags(
        args,
        &[
            "--template-id",
            "--request",
            "--restart-id",
            "--run-id",
            "--replacement-run",
            "--from-plan",
            "--expected-source-epoch",
            "--to-plan",
            "--input",
            "--evidence",
        ],
    )?;
    let template_id = flags
        .single("--template-id")
        .ok_or("evolve restart requires --template-id <id>")?
        .to_owned();

    let request: RestartRequest = if let Some(req_arg) = flags.single("--request") {
        let p = resolve_path(&common.resolved, req_arg);
        let val = if p.is_file() {
            parse_document_file(&p)?
        } else {
            decode_strict_json_value(req_arg.as_bytes())?
        };
        serde_json::from_value(val)?
    } else {
        let run_id = flags
            .single("--run-id")
            .ok_or("evolve restart requires --run-id <id> (or --request <file>)")?
            .to_owned();
        let replacement_run = flags
            .single("--replacement-run")
            .ok_or("evolve restart requires --replacement-run <id>")?
            .to_owned();
        let from_plan = flags
            .single("--from-plan")
            .ok_or("evolve restart requires --from-plan <plan_id>")?
            .to_owned();
        let to_plan = flags
            .single("--to-plan")
            .ok_or("evolve restart requires --to-plan <plan_id>")?
            .to_owned();
        let expected_source_epoch = parse_u64_flag(
            flags.single("--expected-source-epoch"),
            0,
            "--expected-source-epoch",
        )?;
        let restart_id = match flags.single("--restart-id") {
            Some(id) => id.to_owned(),
            None => derive_command_id(None, "restart", &(&run_id, &replacement_run, &to_plan))?,
        };
        let input = build_evidence_record(
            RESTART_INPUT_KIND,
            flags.single("--input"),
            &(&run_id, &replacement_run),
        )?
        .reference;
        let evidence = build_evidence_record(
            RESTART_EVIDENCE_KIND,
            flags.single("--evidence"),
            &(&restart_id, &from_plan, &to_plan),
        )?
        .reference;
        RestartRequest {
            restart_id,
            replacement_run,
            run_id,
            from_plan,
            expected_source_epoch,
            to_plan,
            input,
            evidence,
        }
    };

    let command_id = derive_command_id(
        common.command_id.as_deref(),
        "restart",
        &(&template_id, &request),
    )?;
    let cmd = LiveEvolutionCommand::Apply {
        control_version: LIVE_EVOLUTION_CONTROL_VERSION.to_owned(),
        command_id: command_id.clone(),
        template_id,
        command: Box::new(EvolutionCommand::RestartUnderNewPlan {
            control_version: EVOLUTION_CONTROL_VERSION.to_owned(),
            command_id,
            request: Box::new(request),
        }),
    };
    let commit = commit_evolution_command(&common.store, &common.evolution_id, cmd)?;
    emit_commit(&commit, common.as_json)
}

// ---------------------------------------------------------------------------
// Porcelain subcommands: plan/diff, status, promote, rollback
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PlanTemplateCheck {
    template_id: String,
    from_plan: String,
    candidate_plan: String,
    compatible: bool,
    violations: Vec<RelinkViolation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EvolvePlanReport {
    evolution_id: String,
    logical_ref: String,
    dry_run: bool,
    compatible: bool,
    affected_templates: Vec<PlanTemplateCheck>,
}

#[allow(clippy::too_many_lines)]
fn cmd_plan(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let (common, flags) = parse_evolve_flags(
        args,
        &[
            "--definition",
            "--manifest",
            "--definition-id",
            "--logical-ref",
            "--references",
            "--mode",
        ],
    )?;
    let definition = load_definition_from_flags(&common, &flags)?;
    let logical_ref = flags
        .single("--logical-ref")
        .unwrap_or(&definition.id)
        .to_owned();
    let references = load_optional_references(flags.single("--references"), &common)?;
    let mode = parse_rollout_mode(flags.single("--mode").unwrap_or("active"))?;

    // Isolate dry-run inside a temporary copy of the store — NEVER mutate the real store!
    let temp = tempfile::tempdir()?;
    let dry_store = copy_store_to_temp(&common.store, temp.path())?;
    let evidence = build_evidence_record(
        REVIEW_EVIDENCE_KIND,
        Some("dry-run-plan"),
        &(&logical_ref, &definition),
    )?;
    let publication = LivePublicationCommand {
        logical_ref: logical_ref.clone(),
        definition: definition.clone(),
        references,
        evidence,
        mode,
    };
    let command_id = derive_command_id(None, "dry-run-plan", &publication)?;
    let cmd = LiveEvolutionCommand::PublishAndRelink {
        control_version: LIVE_EVOLUTION_CONTROL_VERSION.to_owned(),
        command_id,
        publication,
    };
    let commit = commit_evolution_command(&dry_store, &common.evolution_id, cmd)?;

    let updates = match commit.receipt.outcome {
        LiveEvolutionOutcome::PublicationApplied { receipt } => receipt.updates,
        other => return Err(format!("unexpected dry-run outcome: {other:?}").into()),
    };

    let mut affected_templates = Vec::with_capacity(updates.len());
    for u in updates {
        let (candidate_plan, violations) = if u.advanced {
            (u.current_plan_id.clone(), Vec::new())
        } else {
            analyze_blocked_template_update(
                &common.store,
                &common.evolution_id,
                &u.template_id,
                &logical_ref,
                &definition,
            )
            .unwrap_or_else(|| (u.current_plan_id.clone(), Vec::new()))
        };
        affected_templates.push(PlanTemplateCheck {
            template_id: u.template_id,
            from_plan: u.previous_plan_id,
            candidate_plan,
            compatible: u.advanced && violations.is_empty(),
            violations,
        });
    }
    let all_compatible = affected_templates.iter().all(|t| t.compatible);

    let report = EvolvePlanReport {
        evolution_id: common.evolution_id,
        logical_ref,
        dry_run: true,
        compatible: all_compatible,
        affected_templates,
    };

    if common.as_json {
        let canonical = canonical_bytes(&report)?;
        println!("{}", String::from_utf8(canonical)?);
    } else {
        println!(
            "Evolution plan (read-only dry-run): partition={} ref={}",
            report.evolution_id, report.logical_ref
        );
        println!(
            "Result: {}",
            if report.compatible {
                "COMPATIBLE (exit 0)"
            } else {
                "BLOCKED by no-widening (exit 1)"
            }
        );
        if report.affected_templates.is_empty() {
            println!("  (no dependent templates using latest_compatible)");
        }
        for check in &report.affected_templates {
            println!(
                "  - template={} compatible={} {} -> {}",
                check.template_id,
                check.compatible,
                short_id(&check.from_plan),
                short_id(&check.candidate_plan)
            );
            if !check.violations.is_empty() {
                println!("    violations: {}", format_violations(&check.violations));
            }
        }
    }

    if all_compatible {
        Ok(())
    } else {
        Err(Box::new(PolicyBlockedError(
            "candidate blocked by no-widening policy".to_owned(),
        )))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EvolveStatusReport {
    evolution_id: String,
    observed_revision: String,
    templates: Vec<EvolutionTemplateStatus>,
    runs_by_plan: BTreeMap<String, usize>,
}

fn cmd_status(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let (common, _) = parse_evolve_flags(args, &[])?;
    let (observed_revision, templates, runs_by_plan) =
        read_partition_templates_and_runs(&common.store, &common.evolution_id)?;

    let report = EvolveStatusReport {
        evolution_id: common.evolution_id,
        observed_revision,
        templates,
        runs_by_plan,
    };

    if common.as_json {
        let canonical = canonical_bytes(&report)?;
        println!("{}", String::from_utf8(canonical)?);
    } else {
        println!(
            "Evolution partition: {} (revision {})",
            report.evolution_id,
            short_id(&report.observed_revision)
        );
        if report.templates.is_empty() {
            println!("  Templates: (none)");
        } else {
            println!("  Templates ({}):", report.templates.len());
            for tpl in &report.templates {
                println!(
                    "    - {}  head={}",
                    tpl.template_id,
                    short_id(&tpl.linked_plan_id)
                );
                if let Some(rollout) = &tpl.rollout {
                    println!(
                        "      rollout={} mode={:?} target={} fallback={}",
                        rollout.decision_id,
                        rollout.mode,
                        short_id(&rollout.target_plan),
                        short_id(&rollout.fallback_plan),
                    );
                }
            }
        }
        if report.runs_by_plan.is_empty() {
            println!("  Persisted runs by PlanId: (none)");
        } else {
            println!("  Persisted runs by PlanId (Rainbow Deployment):");
            for (plan_id, count) in &report.runs_by_plan {
                println!("    - {} : {} run(s)", short_id(plan_id), count);
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
fn cmd_promote(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let (common, flags) = parse_evolve_flags(
        args,
        &[
            "--definition",
            "--manifest",
            "--definition-id",
            "--logical-ref",
            "--references",
            "--template-id",
            "--canary-bps",
            "--evidence",
            "--decision-id",
        ],
    )?;

    let mode = if let Some(bps_str) = flags.single("--canary-bps") {
        RolloutMode::Canary {
            basis_points: parse_bps(bps_str)?,
        }
    } else {
        RolloutMode::Active
    };

    // Mode A: Promote a new definition revision via PublishAndRelink (respecting no-widening).
    if flags.single("--definition").is_some() || flags.single("--manifest").is_some() {
        let definition = load_definition_from_flags(&common, &flags)?;
        let logical_ref = flags
            .single("--logical-ref")
            .unwrap_or(&definition.id)
            .to_owned();
        let references = load_optional_references(flags.single("--references"), &common)?;
        let evidence = build_evidence_record(
            REVIEW_EVIDENCE_KIND,
            flags.single("--evidence"),
            &(&logical_ref, &definition, &mode),
        )?;
        let publication = LivePublicationCommand {
            logical_ref,
            definition,
            references,
            evidence,
            mode,
        };
        let command_id = derive_command_id(common.command_id.as_deref(), "promote", &publication)?;
        let cmd = LiveEvolutionCommand::PublishAndRelink {
            control_version: LIVE_EVOLUTION_CONTROL_VERSION.to_owned(),
            command_id,
            publication,
        };
        let commit = commit_evolution_command(&common.store, &common.evolution_id, cmd)?;
        emit_commit(&commit, common.as_json)?;

        if let LiveEvolutionOutcome::PublicationApplied { ref receipt } = commit.receipt.outcome {
            let blocked: Vec<String> = receipt
                .updates
                .iter()
                .filter(|u| !u.advanced)
                .map(|u| {
                    format!(
                        "{} (retained plan {})",
                        u.template_id,
                        short_id(&u.current_plan_id)
                    )
                })
                .collect();
            if !blocked.is_empty() {
                return Err(Box::new(PolicyBlockedError(format!(
                    "promote blocked by no-widening policy: {}",
                    blocked.join("; ")
                ))));
            }
        }
        return Ok(());
    }

    // Mode B: Advance an existing template's rollout to Active or Canary basis points.
    let template_id = flags
        .single("--template-id")
        .ok_or("evolve promote requires --definition/--manifest or --template-id <id>")?
        .to_owned();
    let status = find_template_status(&common.store, &common.evolution_id, &template_id)?
        .ok_or_else(|| {
            format!(
                "template {template_id:?} not found in partition {:?}",
                common.evolution_id
            )
        })?;
    let prev = status
        .rollout
        .as_ref()
        .ok_or_else(|| format!("template {template_id:?} has no active rollout decision"))?;
    let decision_id = match flags.single("--decision-id") {
        Some(id) => id.to_owned(),
        None => derive_command_id(
            None,
            "promote-decision",
            &(&template_id, &prev.target_plan, &mode),
        )?,
    };
    let decision = RolloutDecision {
        decision_id,
        fallback_plan: prev.fallback_plan.clone(),
        target_plan: prev.target_plan.clone(),
        mode,
    };
    let command_id = derive_command_id(
        common.command_id.as_deref(),
        "promote-rollout",
        &(&template_id, &decision),
    )?;
    let cmd = LiveEvolutionCommand::Apply {
        control_version: LIVE_EVOLUTION_CONTROL_VERSION.to_owned(),
        command_id: command_id.clone(),
        template_id,
        command: Box::new(EvolutionCommand::SetRollout {
            control_version: EVOLUTION_CONTROL_VERSION.to_owned(),
            command_id,
            decision,
        }),
    };
    let commit = commit_evolution_command(&common.store, &common.evolution_id, cmd)?;
    emit_commit(&commit, common.as_json)
}

fn cmd_rollback(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let (common, flags) = parse_evolve_flags(args, &["--template-id", "--decision-id"])?;
    let template_id = flags
        .single("--template-id")
        .ok_or("evolve rollback requires --template-id <id>")?
        .to_owned();
    let status = find_template_status(&common.store, &common.evolution_id, &template_id)?
        .ok_or_else(|| {
            format!(
                "template {template_id:?} not found in partition {:?}",
                common.evolution_id
            )
        })?;
    let prev = status
        .rollout
        .as_ref()
        .ok_or_else(|| format!("template {template_id:?} has no active rollout decision"))?;
    let decision_id = match flags.single("--decision-id") {
        Some(id) => id.to_owned(),
        None => derive_command_id(
            None,
            "rollback-decision",
            &(&template_id, &prev.decision_id),
        )?,
    };
    let decision = RolloutDecision {
        decision_id,
        fallback_plan: prev.fallback_plan.clone(),
        target_plan: prev.target_plan.clone(),
        mode: RolloutMode::RolledBack,
    };
    let command_id = derive_command_id(
        common.command_id.as_deref(),
        "rollback",
        &(&template_id, &decision),
    )?;
    let cmd = LiveEvolutionCommand::Apply {
        control_version: LIVE_EVOLUTION_CONTROL_VERSION.to_owned(),
        command_id: command_id.clone(),
        template_id,
        command: Box::new(EvolutionCommand::SetRollout {
            control_version: EVOLUTION_CONTROL_VERSION.to_owned(),
            command_id,
            decision,
        }),
    };
    let commit = commit_evolution_command(&common.store, &common.evolution_id, cmd)?;
    emit_commit(&commit, common.as_json)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn find_template_status(
    store: &StoreBackend,
    evolution_id: &str,
    template_id: &str,
) -> Result<Option<EvolutionTemplateStatus>, Box<dyn std::error::Error>> {
    let (_, templates, _) = read_partition_templates_and_runs(store, evolution_id)?;
    Ok(templates.into_iter().find(|t| t.template_id == template_id))
}

fn read_template_current_plan(
    store: &StoreBackend,
    evolution_id: &str,
    template_id: &str,
) -> Option<(PlanTemplate, SealedPlan)> {
    let mut providers = NoEvolutionProviders;
    match store {
        StoreBackend::Sqlite { path, domain } => {
            let sqlite = SqliteStore::open_read_only(path, domain).ok()?;
            let mut ctrl = DurableStoreControl::open(sqlite).ok()?;
            ctrl.evolution(&mut providers)
                .read_template_current(evolution_id, template_id)
                .ok()?
                .value
        }
        StoreBackend::Dir { path } => {
            let dir_store = DirectoryStore::open_read_only(path).ok()?;
            let mut ctrl = DurableStoreControl::open(dir_store).ok()?;
            ctrl.evolution(&mut providers)
                .read_template_current(evolution_id, template_id)
                .ok()?
                .value
        }
    }
}

fn analyze_blocked_template_update(
    store: &StoreBackend,
    evolution_id: &str,
    template_id: &str,
    logical_ref: &str,
    new_definition: &Definition,
) -> Option<(String, Vec<RelinkViolation>)> {
    let (template, current_plan) = read_template_current_plan(store, evolution_id, template_id)?;
    let mut candidate = current_plan.candidate.clone();
    let local_names: Vec<String> = template
        .references
        .iter()
        .filter(|r| r.logical_ref == logical_ref)
        .map(|r| r.local_definition.clone())
        .collect();
    for local_name in local_names {
        let mut mapped = new_definition.clone();
        mapped.id.clone_from(&local_name);
        if let Some(slot) = candidate
            .definitions
            .iter_mut()
            .find(|d| d.id == local_name)
        {
            *slot = mapped;
        } else {
            candidate.definitions.push(mapped);
        }
    }
    let candidate_sealed = seal_plan(candidate).ok()?;
    let compat = analyze_relink(&current_plan, &candidate_sealed).ok()?;
    Some((candidate_sealed.plan_id, compat.violations))
}

fn load_definition_from_flags(
    common: &EvolveCommon,
    flags: &ParsedFlags,
) -> Result<Definition, Box<dyn std::error::Error>> {
    if let Some(def_arg) = flags.single("--definition") {
        let p = resolve_path(&common.resolved, def_arg);
        let val = if p.is_file() {
            parse_document_file(&p)?
        } else {
            decode_strict_json_value(def_arg.as_bytes())?
        };
        return Ok(serde_json::from_value(val)?);
    }

    let manifest_path = flags
        .single("--manifest")
        .map(|p| resolve_path(&common.resolved, p))
        .or_else(|| common.resolved.manifest.clone())
        .ok_or("requires --definition <json|yaml> or --manifest <telic.yaml>")?;
    let compiled = compile_manifest(&manifest_path, &common.resolved.package_dirs)?;
    let target_id = flags
        .single("--definition-id")
        .unwrap_or(&compiled.sealed_plan.candidate.entry);
    compiled
        .sealed_plan
        .candidate
        .definitions
        .into_iter()
        .find(|d| d.id == target_id)
        .ok_or_else(|| {
            format!(
                "definition {target_id:?} not found in manifest {}",
                manifest_path.display()
            )
            .into()
        })
}

fn load_optional_references(
    raw: Option<&str>,
    common: &EvolveCommon,
) -> Result<Vec<SubflowReference>, Box<dyn std::error::Error>> {
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    let p = resolve_path(&common.resolved, raw);
    let val = if p.is_file() {
        parse_document_file(&p)?
    } else {
        decode_strict_json_value(raw.as_bytes())?
    };
    Ok(serde_json::from_value(val)?)
}

fn build_template_from_manifest(
    template_id: String,
    mut candidate: telic_core::PlanCandidate,
    ref_specs: &[String],
) -> Result<PlanTemplate, Box<dyn std::error::Error>> {
    let mut references = Vec::with_capacity(ref_specs.len());
    for spec in ref_specs {
        let (local, rhs) = spec.split_once('=').ok_or_else(|| {
            format!(
                "invalid --ref {spec:?}; expected <local>=<logical>[:latest_compatible|pinned:<rev>]"
            )
        })?;
        let (logical_ref, strategy) = if let Some((lref, strat)) = rhs.split_once(':') {
            let parsed_strat = if strat == "latest_compatible" {
                ReferenceStrategy::LatestCompatible
            } else if let Some(rev) = strat.strip_prefix("pinned:") {
                ReferenceStrategy::Pinned {
                    revision_id: rev.to_owned(),
                }
            } else {
                return Err(format!(
                    "invalid --ref strategy {strat:?}; expected latest_compatible or pinned:<rev>"
                )
                .into());
            };
            (lref.to_owned(), parsed_strat)
        } else {
            (rhs.to_owned(), ReferenceStrategy::LatestCompatible)
        };

        let mut input_schema = json!({"type": "object"});
        let mut output_schema = json!({"type": "object"});
        if let Some(pos) = candidate.definitions.iter().position(|d| d.id == local) {
            let removed = candidate.definitions.remove(pos);
            input_schema = removed.input_schema;
            output_schema = removed.output_schema;
        }
        references.push(SubflowReference {
            local_definition: local.to_owned(),
            logical_ref,
            strategy,
            input_schema,
            output_schema,
        });
    }

    Ok(PlanTemplate {
        template_id,
        candidate,
        references,
    })
}

fn copy_store_to_temp(
    store: &StoreBackend,
    temp_root: &Path,
) -> Result<StoreBackend, Box<dyn std::error::Error>> {
    match store {
        StoreBackend::Sqlite { path, domain } => {
            if !path.is_file() {
                return Err(format!("store does not exist: {}", path.display()).into());
            }
            let dest = temp_root.join("dry-run.sqlite3");
            fs::copy(path, &dest)?;
            for suffix in ["-wal", "-shm"] {
                let mut sidecar = path.as_os_str().to_os_string();
                sidecar.push(suffix);
                let sidecar_path = PathBuf::from(sidecar);
                if sidecar_path.is_file() {
                    let mut dst_sidecar = dest.as_os_str().to_os_string();
                    dst_sidecar.push(suffix);
                    let _ = fs::copy(&sidecar_path, PathBuf::from(dst_sidecar));
                }
            }
            Ok(StoreBackend::Sqlite {
                path: dest,
                domain: domain.clone(),
            })
        }
        StoreBackend::Dir { path } => {
            if !path.is_dir() {
                return Err(format!("directory store does not exist: {}", path.display()).into());
            }
            let dest = temp_root.join("dry-run-dir");
            copy_dir_recursive(path, &dest)?;
            Ok(StoreBackend::Dir { path: dest })
        }
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let dst_path = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_recursive(&entry.path(), &dst_path)?;
        } else {
            fs::copy(entry.path(), dst_path)?;
        }
    }
    Ok(())
}

fn parse_rollout_mode(raw: &str) -> Result<RolloutMode, Box<dyn std::error::Error>> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "active" => Ok(RolloutMode::Active),
        "shadow" => Ok(RolloutMode::Shadow),
        "rolled_back" | "rolled-back" | "rollback" => Ok(RolloutMode::RolledBack),
        other => {
            if let Some(bps_str) = other.strip_prefix("canary:") {
                let bps = parse_bps(bps_str)?;
                Ok(RolloutMode::Canary { basis_points: bps })
            } else {
                Err(format!(
                    "invalid rollout mode {raw:?}; expected active, shadow, canary:<0..=10000>, or rolled_back"
                )
                .into())
            }
        }
    }
}

fn parse_bps(raw: &str) -> Result<u16, Box<dyn std::error::Error>> {
    let bps: u16 = raw
        .parse()
        .map_err(|_| format!("invalid basis_points {raw:?}; expected integer in 0..=10000"))?;
    if bps > 10_000 {
        return Err(format!("basis_points {bps} exceeds maximum 10000").into());
    }
    Ok(bps)
}

fn parse_u64_flag(
    raw: Option<&str>,
    default: u64,
    flag: &str,
) -> Result<u64, Box<dyn std::error::Error>> {
    match raw {
        None => Ok(default),
        Some(v) => v
            .parse::<u64>()
            .map_err(|_| format!("invalid integer for {flag}: {v:?}").into()),
    }
}

fn derive_command_id<T: Serialize>(
    explicit: Option<&str>,
    prefix: &str,
    payload: &T,
) -> Result<String, Box<dyn std::error::Error>> {
    if let Some(id) = explicit {
        return Ok(id.to_owned());
    }
    let bytes = canonical_bytes(payload)?;
    let digest = sha256_bytes(&bytes);
    let short: String = digest.chars().take(16).collect();
    Ok(format!("cli:{prefix}:{short}"))
}

fn build_evidence_record<T: Serialize>(
    kind: &str,
    explicit: Option<&str>,
    fallback_payload: &T,
) -> Result<ArtifactRecord, Box<dyn std::error::Error>> {
    let bytes = match explicit {
        Some(raw) => {
            if let Ok(val) = decode_strict_json_value(raw.as_bytes()) {
                canonical_bytes(&val)?
            } else {
                canonical_bytes(&json!({ "note": raw }))?
            }
        }
        None => canonical_bytes(fallback_payload)?,
    };
    let reference = artifact_ref(kind, &bytes)?;
    Ok(ArtifactRecord { reference, bytes })
}

fn resolve_path(resolved: &ResolvedWorkspace, raw: &str) -> PathBuf {
    let p = Path::new(raw);
    if p.is_absolute() {
        return p.to_path_buf();
    }
    let from_start = resolved.start_dir.join(p);
    if from_start.exists() {
        return from_start;
    }
    resolved.workspace_root.join(p)
}

fn format_violations(violations: &[RelinkViolation]) -> String {
    violations
        .iter()
        .map(|v| serde_json::to_string(v).unwrap_or_else(|_| format!("{v:?}")))
        .collect::<Vec<_>>()
        .join(", ")
}

fn emit_commit(commit: &EvolutionCommit, as_json: bool) -> Result<(), Box<dyn std::error::Error>> {
    if as_json {
        let canonical = canonical_bytes(commit)?;
        println!("{}", String::from_utf8(canonical)?);
    } else {
        println!(
            "Evolution commit: receipt={} observed={} committed={}",
            short_id(&commit.receipt.receipt_id),
            short_id(&commit.observed_revision),
            commit
                .committed_revision
                .as_deref()
                .map_or_else(|| "replayed".to_owned(), short_id),
        );
        match &commit.receipt.outcome {
            LiveEvolutionOutcome::DefinitionPublished { revision } => {
                println!(
                    "  published definition ref={} rev={}",
                    revision.logical_ref,
                    short_id(&revision.revision_id)
                );
            }
            LiveEvolutionOutcome::TemplateRegistered { linked } => {
                println!(
                    "  registered template plan={}",
                    short_id(&linked.plan.plan_id)
                );
            }
            LiveEvolutionOutcome::PublicationApplied { receipt } => {
                println!(
                    "  published ref={} rev={} ({} template update(s))",
                    receipt.revision.logical_ref,
                    short_id(&receipt.revision.revision_id),
                    receipt.updates.len()
                );
                for u in &receipt.updates {
                    println!(
                        "    - template={} advanced={} current_plan={}",
                        u.template_id,
                        u.advanced,
                        short_id(&u.current_plan_id)
                    );
                }
            }
            LiveEvolutionOutcome::Applied => println!("  applied rollout/observation"),
            LiveEvolutionOutcome::OccurrenceSelected { pin } => {
                println!(
                    "  pinned occurrence={} plan={}",
                    pin.occurrence_id,
                    short_id(&pin.plan_id)
                );
            }
            LiveEvolutionOutcome::GateApplied { transition } => {
                println!(
                    "  gate applied outcome={:?} next_decision={}",
                    transition.evaluation.outcome, transition.to_decision
                );
            }
            LiveEvolutionOutcome::RestartAuthorized { receipt } => {
                println!(
                    "  restart authorized replacement_run={} target_plan={}",
                    receipt.request.replacement_run,
                    short_id(&receipt.target_plan.plan_id)
                );
            }
            other => println!("  outcome={other:?}"),
        }
    }
    Ok(())
}

fn short_id(id: &str) -> String {
    if id.len() > 22 {
        format!("{}...", &id[..22])
    } else {
        id.to_owned()
    }
}
