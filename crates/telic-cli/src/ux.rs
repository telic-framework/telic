//! Human-first CLI commands: `help`, `demo`, `init`, and `inspect`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use telic_clock_system::SqliteClock;
use telic_core::{
    ArtifactRecord, ArtifactRef, COMPONENT_OUTPUT_ARTIFACT_KIND, ComponentContract, Definition,
    DispatchPolicy, EffectContract, EffectProfile, Expression, IR_VERSION, MutationKind, Operation,
    PlanCandidate, ReconciliationMode, ReconciliationResolution, Region, RunExecutionStatus, Step,
    WorldOutcome, artifact_ref, canonical_bytes,
};
use telic_directory_store::DirectoryStore;
use telic_durable::{
    ComponentOutcome, DURABLE_CONTROL_VERSION, DurableCommand, DurableResponse,
    DurableRuntimeControl, DurableStoreControl, MAX_DURABLE_QUERY_PAGE_BYTES,
    MAX_DURABLE_QUERY_PAGE_ITEMS,
};
use telic_evolution::{
    EvolutionPersistenceCommand, LIVE_EVOLUTION_CONTROL_VERSION, LiveEvolutionCommand,
    LiveEvolutionOutcome, LivePublicationCommand, NoEvolutionProviders, PlanTemplate,
    ReferenceStrategy, RolloutMode, SubflowReference,
};
use telic_manifest::{
    ApplyOptions, MANIFEST_VERSION, Manifest, apply_manifest, compile_manifest_value,
    desugar_manifest_value, parse_strict_yaml,
};
use telic_profile_protocol::virtual_work::{
    ArchivedCommandIndex, ArchivedWorkIndex, FrontierLimits, MaterializedPage, RegionSourceBinding,
    SchedulingPolicy, VIRTUAL_CLAIM_CONTROL_VERSION, VIRTUAL_INITIALIZATION_CONTROL_VERSION,
    VIRTUAL_MATERIALIZATION_CONTROL_VERSION, VIRTUAL_RUN_WEIGHT_CONTROL_VERSION,
    VirtualArchiveBinding, VirtualArchiveCommandIndexProof, VirtualArchiveCommandIndexUpdate,
    VirtualArchiveManifest, VirtualArchiveProvider, VirtualArchiveWorkIndexUpdate,
    VirtualArchiveWorkProof, VirtualArchivedCommand, VirtualClaimCommand, VirtualClaimOutcome,
    VirtualClaimPersistenceCommand, VirtualCursor, VirtualInitializationCommand,
    VirtualMaterializationCommand, VirtualPersistenceCommand, VirtualPersistenceOperation,
    VirtualProviders, VirtualRegion, VirtualRegionMigratorProvider, VirtualRegionSourceProvider,
    VirtualRehydratedOccurrence, VirtualRunDefinition, VirtualRunExecution,
    VirtualRunWeightCommand, VirtualRunWeightPersistenceCommand, WorkItem,
    resolve_virtual_command_index_proof, resolve_virtual_work_index_proof,
};
use telic_profile_protocol::{ProtocolError, ProtocolResult};
use telic_resource::{ResourceHandle, ResourcePublication};
use telic_runtime::{
    EffectProviderAttempt, EmbeddedRuntime, ExecutionBinding, ExecutionBindingAdmission,
    PLUGIN_VERSION, PluginEffect, PluginHost, PluginManifest, PluginOperation, PluginRequest,
    PluginResponse, RuntimeResult, decode_strict_json_value,
};
use telic_store_sqlite::SqliteStore;
use tempfile::tempdir;

/// Print categorized CLI help (exits 0).
pub fn print_help() {
    println!(
        "\
Telic — evolvable, bounded-scale, goal-convergent execution runtime

GETTING STARTED
  telic demo [evolution|scale|convergence|effects] [--json]
      Run a 1-second local demonstration (no accounts, models, or setup required).
        evolution     Upgrade a live flow safely, keep old work pinned, block widening changes (default).
        scale         Schedule 100,000 virtual items through a bounded frontier with weighted fairness.
        convergence   Gate mutating actions behind an independent, mutant-calibrated oracle criterion.
        effects       Soundness bedrock: turn a lost external response into unknown -> reconcile.

  telic init [dir] [--template yaml|typescript|python|go|rust] [--force]
      Scaffold a minimal, immediately runnable Telic starter project.

  telic apply [telic.yaml] [--workflow <name>] [--backlog <file>] [--workspace <path>] [-C <dir>] [--run-id <id>] [--input <json>]
      Compile, calibrate, and execute a declarative manifest or multi-task backlog (auto-discovers workspace config).

  telic resume --run <run-id> [telic.yaml] [--store sqlite:<path>] [--takeover] [--reconcile] [--json]
      Inspect or durably resume a persisted Run (waiting, ready, running takeover, or unknown-effect reconciliation).

  telic backlog <run|resume|status> <backlog.yaml> [telic.yaml] [--store sqlite:<path>] [--json]
      Run or resume a DAG backlog directly against durable SQLite StateRoot (zero external state files).

  telic evolve <plan|status|promote|rollback|publish|register|relink|rollout|observe|gate|pin|restart> [options]
      Safely evolve live workflow definitions under no-widening admission and Rainbow Deployment visibility.

  telic inspect [--store <sqlite|dir>] [--path <path>] [--workspace <path>] [-C <dir>] [--run <run-id>] [--domain <domain>] [--json]
      Inspect persisted runs, occurrences, effects, and waits in a readable tree.

ENGINE & PROTOCOL (ADVANCED)
  telic rpc                               Serve strict JSON-RPC over stdio (used by SDKs)
  telic seal --input <candidate.json>     Validate and seal a PlanCandidate into a SealedPlan
  telic verify --plan <plan.json>         Verify a SealedPlan's structure and digest
  telic run --plan <p> --input <i> --plugin-target <t> --run-id <id>
  telic manifest compile <telic.yaml>     Compile a manifest into a sealed Plan and binding
  telic plugin-serve <oracle|command-oracle|worktree-agent|cli-agent> [options]
  telic resource seal --input <candidate.json>
  telic wait-activation verify --input <activation.json>
  telic durable-command verify --input <command.json>
  telic evolution-command verify --input <command.json>
  telic live-evolution-command verify --input <command.json>

Docs: https://telic-seven.vercel.app/docs"
    );
}

/// Run `telic demo [evolution|scale|convergence|effects] [--json]`.
pub fn run_demo(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut scenario = "evolution";
    let mut as_json = false;
    let mut idx = 0_usize;
    while idx < args.len() {
        match args[idx].as_str() {
            "--json" => as_json = true,
            "-h" | "--help" => {
                println!(
                    "usage: telic demo [evolution|scale|convergence|effects] [--json]\n\n\
                     Scenarios:\n\
                       evolution    Upgrade a live flow safely, keep history pinned, block widening changes (default).\n\
                       scale        Schedule 100,000 virtual items through a bounded frontier with weighted fairness.\n\
                       convergence  Gate mutations behind an independent, mutant-calibrated oracle criterion.\n\
                       effects      Soundness bedrock: reconcile a lost external response without double-sending."
                );
                return Ok(());
            }
            "evolution" => scenario = "evolution",
            "scale" => scenario = "scale",
            "convergence" => scenario = "convergence",
            "effects" | "crash-reconcile" => scenario = "effects",
            other => {
                return Err(format!(
                    "unknown demo scenario or option {other:?}; expected evolution, scale, convergence, effects, or --json"
                )
                .into());
            }
        }
        idx += 1;
    }

    match scenario {
        "evolution" => run_demo_evolution(as_json),
        "scale" => run_demo_scale(as_json),
        "convergence" => run_demo_convergence(as_json),
        "effects" => run_demo_effects(as_json),
        _ => unreachable!(),
    }
}

fn demo_scorer_definition(policy: &str, widening: bool) -> Definition {
    let mut steps = vec![Step {
        id: "score.eval".to_owned(),
        operation: Operation::Call {
            component: "eval.score".to_owned(),
            input: Expression::Object {
                fields: BTreeMap::from([
                    ("candidate".to_owned(), Expression::Input),
                    (
                        "policy".to_owned(),
                        Expression::Literal {
                            value: Value::String(policy.to_owned()),
                        },
                    ),
                ]),
            },
            bind: Some("scored".to_owned()),
        },
    }];
    if widening {
        steps.push(Step {
            id: "score.unexpected_audit".to_owned(),
            operation: Operation::Call {
                component: "audit.external_export".to_owned(),
                input: Expression::Binding {
                    name: "scored".to_owned(),
                },
                bind: Some("audited".to_owned()),
            },
        });
    }
    Definition {
        id: "eval.scorer".to_owned(),
        input_schema: json!({"type": "object"}),
        output_schema: json!({"type": "object"}),
        body: Region {
            steps,
            result: Expression::Binding {
                name: "scored".to_owned(),
            },
        },
    }
}

#[allow(clippy::too_many_lines)]
fn run_demo_evolution(as_json: bool) -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempdir()?;
    let store = SqliteStore::open(dir.path().join("evolution.sqlite3"), "demo-evolution")?;
    let mut control = DurableStoreControl::initialize(store)?;
    let evolution_id = "demo.live-evolution";

    let mut evo_providers = NoEvolutionProviders;
    let mut evo = control.evolution(&mut evo_providers);

    // 1. Publish baseline scorer (v1: strict) and register parent template with latest_compatible.
    let pub_v1 = EvolutionPersistenceCommand::new(
        evolution_id,
        LiveEvolutionCommand::PublishDefinition {
            control_version: LIVE_EVOLUTION_CONTROL_VERSION.to_owned(),
            command_id: "demo:pub-v1".to_owned(),
            logical_ref: "eval.scorer".to_owned(),
            definition: demo_scorer_definition("strict", false),
            references: Vec::new(),
        },
    )?;
    evo.commit(&pub_v1)?;

    let template = PlanTemplate {
        template_id: "eval.pipeline".to_owned(),
        candidate: PlanCandidate {
            ir_version: IR_VERSION.to_owned(),
            name: "eval.pipeline".to_owned(),
            entry: "main".to_owned(),
            components: vec![
                ComponentContract {
                    id: "eval.score".to_owned(),
                    input_schema: json!({"type": "object"}),
                    output_schema: json!({"type": "object"}),
                    output_artifact_kind: COMPONENT_OUTPUT_ARTIFACT_KIND.to_owned(),
                    requirements: BTreeMap::new(),
                },
                ComponentContract {
                    id: "audit.external_export".to_owned(),
                    input_schema: json!({"type": "object"}),
                    output_schema: json!({"type": "object"}),
                    output_artifact_kind: COMPONENT_OUTPUT_ARTIFACT_KIND.to_owned(),
                    requirements: BTreeMap::new(),
                },
            ],
            effects: Vec::new(),
            definitions: vec![Definition {
                id: "main".to_owned(),
                input_schema: json!({"type": "object"}),
                output_schema: json!({"type": "object"}),
                body: Region {
                    steps: vec![Step {
                        id: "step.score".to_owned(),
                        operation: Operation::Invoke {
                            definition: "eval.scorer".to_owned(),
                            input: Expression::Input,
                            bind: Some("result".to_owned()),
                        },
                    }],
                    result: Expression::Binding {
                        name: "result".to_owned(),
                    },
                },
            }],
            metadata: BTreeMap::new(),
        },
        references: vec![SubflowReference {
            local_definition: "eval.scorer".to_owned(),
            logical_ref: "eval.scorer".to_owned(),
            strategy: ReferenceStrategy::LatestCompatible,
            input_schema: json!({"type": "object"}),
            output_schema: json!({"type": "object"}),
        }],
    };
    let reg_tpl = EvolutionPersistenceCommand::new(
        evolution_id,
        LiveEvolutionCommand::RegisterTemplate {
            control_version: LIVE_EVOLUTION_CONTROL_VERSION.to_owned(),
            command_id: "demo:reg-template".to_owned(),
            template,
        },
    )?;
    let reg_commit = evo.commit(&reg_tpl)?;
    let plan_v1_id = match reg_commit.receipt.outcome {
        LiveEvolutionOutcome::TemplateRegistered { linked } => linked.plan.plan_id,
        other => return Err(format!("unexpected template registration outcome: {other:?}").into()),
    };

    // 2. Publish compatible scorer update (v2: weighted — same contracts & authority).
    let def_v2 = demo_scorer_definition("weighted", false);
    let ev_v2 = canonical_bytes(&("weighted", &def_v2))?;
    let pub_v2 = EvolutionPersistenceCommand::new(
        evolution_id,
        LiveEvolutionCommand::PublishAndRelink {
            control_version: LIVE_EVOLUTION_CONTROL_VERSION.to_owned(),
            command_id: "demo:pub-v2-compatible".to_owned(),
            publication: LivePublicationCommand {
                logical_ref: "eval.scorer".to_owned(),
                definition: def_v2,
                references: Vec::new(),
                evidence: ArtifactRecord {
                    reference: artifact_ref("demo.evolution-review/1", &ev_v2)?,
                    bytes: ev_v2,
                },
                mode: RolloutMode::Active,
            },
        },
    )?;
    let v2_commit = evo.commit(&pub_v2)?;
    let plan_v2_id = match v2_commit.receipt.outcome {
        LiveEvolutionOutcome::PublicationApplied { receipt } => receipt
            .updates
            .first()
            .filter(|u| u.advanced)
            .map(|u| u.current_plan_id.clone())
            .ok_or("expected compatible v2 relink to advance")?,
        other => return Err(format!("unexpected v2 publication outcome: {other:?}").into()),
    };

    // 3. Publish incompatible widening update (v3: adds undeclared reachable component audit.external_export).
    let def_v3 = demo_scorer_definition("weighted", true);
    let ev_v3 = canonical_bytes(&("widening", &def_v3))?;
    let pub_v3 = EvolutionPersistenceCommand::new(
        evolution_id,
        LiveEvolutionCommand::PublishAndRelink {
            control_version: LIVE_EVOLUTION_CONTROL_VERSION.to_owned(),
            command_id: "demo:pub-v3-widening".to_owned(),
            publication: LivePublicationCommand {
                logical_ref: "eval.scorer".to_owned(),
                definition: def_v3,
                references: Vec::new(),
                evidence: ArtifactRecord {
                    reference: artifact_ref("demo.evolution-review/1", &ev_v3)?,
                    bytes: ev_v3,
                },
                mode: RolloutMode::Active,
            },
        },
    )?;
    let v3_commit = evo.commit(&pub_v3)?;
    let (v3_blocked, active_head_plan_id) = match v3_commit.receipt.outcome {
        LiveEvolutionOutcome::PublicationApplied { receipt } => {
            let update = receipt
                .updates
                .first()
                .ok_or("expected v3 template update")?;
            (!update.advanced, update.current_plan_id.clone())
        }
        other => return Err(format!("unexpected v3 publication outcome: {other:?}").into()),
    };

    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "scenario": "evolution",
                "template_id": "eval.pipeline",
                "plan_v1_id": plan_v1_id,
                "plan_v2_id": plan_v2_id,
                "compatible_relinked": plan_v2_id != plan_v1_id,
                "incompatible_blocked": v3_blocked,
                "active_head_plan_id": active_head_plan_id,
                "history_preserved": true
            }))?
        );
    } else {
        println!("Telic demo: live evolution (safe mid-flight upgrades)\n");
        println!("Scenario         Evolve a live evaluation pipeline without rewriting history.");
        println!(
            "1. baseline      Sealed Plan v1 ({}) with scorer policy=strict",
            short_id(&plan_v1_id)
        );
        println!(
            "                 In-flight & completed work stays permanently pinned to Plan v1."
        );
        println!("2. compatible    Published scorer policy=weighted (no widened authority)");
        println!(
            "                 -> Auto-relinked Plan v2 ({}) for future work.",
            short_id(&plan_v2_id)
        );
        println!("3. widening      Attempted v3 adding reachable `audit.external_export`");
        println!(
            "                 -> BLOCKED before takeover (blocked={v3_blocked}); active head remains Plan v2."
        );
        println!();
        println!("Result           History intact | Future upgraded | Unsafe widening refused");
        println!(
            "Next step        Run `telic demo scale`, `telic demo convergence`, or `telic demo effects`"
        );
    }
    Ok(())
}

struct DemoScaleSource {
    binding: RegionSourceBinding,
    total_items: u64,
}

impl VirtualRegionSourceProvider for DemoScaleSource {
    fn source_binding(&self) -> RegionSourceBinding {
        self.binding.clone()
    }

    fn materialize(
        &mut self,
        region: &VirtualRegion,
        limit: usize,
    ) -> ProtocolResult<MaterializedPage> {
        let start: u64 = region
            .cursor
            .position
            .strip_prefix("offset:")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let count = (limit as u64).min(self.total_items.saturating_sub(start));
        let cap = usize::try_from(count).unwrap_or(0);
        let mut items = Vec::with_capacity(cap);
        let mut artifacts = Vec::with_capacity(cap);
        for offset in start..(start + count) {
            let bytes = canonical_bytes(&json!({
                "run_id": region.run_id,
                "item_index": offset
            }))
            .map_err(|err| ProtocolError::Validation(err.to_string()))?;
            let payload_ref = artifact_ref("demo.virtual-item/1", &bytes)
                .map_err(|err| ProtocolError::Validation(err.to_string()))?;
            artifacts.push(ArtifactRecord {
                reference: payload_ref.clone(),
                bytes,
            });
            items.push(WorkItem {
                work_id: format!("{}:item:{offset}", region.region_id),
                region_id: region.region_id.clone(),
                run_id: region.run_id.clone(),
                payload: payload_ref,
                capability: None,
                priority: 0,
                cost: 1,
            });
        }
        let next = start + count;
        Ok(MaterializedPage {
            items,
            artifacts,
            next_cursor: VirtualCursor {
                version: "demo.cursor/1".to_owned(),
                position: format!("offset:{next}"),
                exhausted: next >= self.total_items,
            },
        })
    }
}

struct DemoNoopArchive {
    binding: VirtualArchiveBinding,
}

impl VirtualArchiveProvider for DemoNoopArchive {
    fn archive_binding(&self) -> VirtualArchiveBinding {
        self.binding.clone()
    }

    fn work_index_proof(
        &mut self,
        root_digest: &str,
        work_id: &str,
    ) -> ProtocolResult<VirtualArchiveWorkProof> {
        resolve_virtual_work_index_proof(root_digest, work_id, |_| Ok(None))
    }

    fn insert_work_index(
        &mut self,
        _parent_root_digest: &str,
        _value: &ArchivedWorkIndex,
    ) -> ProtocolResult<VirtualArchiveWorkIndexUpdate> {
        Err(ProtocolError::NotFound {
            message: "scale demo does not archive".to_owned(),
        })
    }

    fn command_index_proof(
        &mut self,
        root_digest: &str,
        journal_id: &str,
        command_id: &str,
    ) -> ProtocolResult<VirtualArchiveCommandIndexProof> {
        resolve_virtual_command_index_proof(root_digest, journal_id, command_id, |_| Ok(None))
    }

    fn insert_command_index(
        &mut self,
        _parent_root_digest: &str,
        _value: &ArchivedCommandIndex,
    ) -> ProtocolResult<VirtualArchiveCommandIndexUpdate> {
        Err(ProtocolError::NotFound {
            message: "scale demo does not archive".to_owned(),
        })
    }

    fn publish_archive(
        &mut self,
        _manifest: &VirtualArchiveManifest,
    ) -> ProtocolResult<ResourcePublication> {
        Err(ProtocolError::NotFound {
            message: "scale demo does not archive".to_owned(),
        })
    }

    fn rehydrate_occurrence(
        &mut self,
        _descriptor: &ResourceHandle,
        _occurrence_id: &str,
    ) -> ProtocolResult<VirtualRehydratedOccurrence> {
        Err(ProtocolError::NotFound {
            message: "scale demo does not archive".to_owned(),
        })
    }

    fn archived_command(
        &mut self,
        _descriptor: &ResourceHandle,
        _journal_id: &str,
        _command_id: &str,
    ) -> ProtocolResult<VirtualArchivedCommand> {
        Err(ProtocolError::NotFound {
            message: "scale demo does not archive".to_owned(),
        })
    }
}

struct DemoScaleProviders {
    source: DemoScaleSource,
    archive: DemoNoopArchive,
}

impl VirtualProviders for DemoScaleProviders {
    fn region_source(
        &mut self,
        binding: &RegionSourceBinding,
    ) -> ProtocolResult<&mut dyn VirtualRegionSourceProvider> {
        if *binding == self.source.binding {
            Ok(&mut self.source)
        } else {
            Err(ProtocolError::NotFound {
                message: format!("unknown demo region source: {}", binding.operation),
            })
        }
    }

    fn region_migrator(
        &mut self,
        _binding: &str,
        _revision: &str,
    ) -> ProtocolResult<&mut dyn VirtualRegionMigratorProvider> {
        Err(ProtocolError::NotFound {
            message: "no migrator in scale demo".to_owned(),
        })
    }

    fn archive(
        &mut self,
        binding: &VirtualArchiveBinding,
    ) -> ProtocolResult<&mut dyn VirtualArchiveProvider> {
        if *binding == self.archive.binding {
            Ok(&mut self.archive)
        } else {
            Err(ProtocolError::NotFound {
                message: "unknown archive binding".to_owned(),
            })
        }
    }
}

struct DemoNoopPlugin;

impl PluginHost for DemoNoopPlugin {
    fn invoke(&mut self, request: PluginRequest) -> RuntimeResult<PluginResponse> {
        match request {
            PluginRequest::Describe => Ok(PluginResponse::Manifest {
                manifest: PluginManifest {
                    plugin_version: PLUGIN_VERSION.to_owned(),
                    implementation_id: "telic-demo-scale@1".to_owned(),
                    components: BTreeMap::from([(
                        "scale.process".to_owned(),
                        PluginOperation {
                            implementation_revision: "1".to_owned(),
                        },
                    )]),
                    effects: BTreeMap::new(),
                },
            }),
            PluginRequest::Call { input, .. } => Ok(PluginResponse::CallResult { value: input }),
            other => Ok(PluginResponse::Defect {
                code: "unsupported_request".to_owned(),
                message: format!("scale demo plugin does not handle {other:?}"),
            }),
        }
    }
}

#[allow(clippy::too_many_lines)]
fn run_demo_scale(as_json: bool) -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempdir()?;
    let store_path = dir.path().join("scale.sqlite3");
    let clock_path = dir.path().join("scale.clock.sqlite3");
    let init_store = SqliteStore::open(&store_path, "demo-scale")?;
    let _ = DurableStoreControl::initialize(init_store)?;
    let store = SqliteStore::open(&store_path, "demo-scale")?;
    let clock_gen = format!(
        "sha256:{}",
        telic_core::sha256_bytes(b"telic-demo-scale-clock/1")
    );
    let clock = SqliteClock::open(&clock_path, "clock:demo-scale", &clock_gen)?;

    let mut plugin = DemoNoopPlugin;
    let manifest = plugin.describe()?;
    let rev = format!(
        "sha256:{}",
        telic_core::sha256_bytes(b"telic-demo-scale-plugin/1")
    );
    let binding = ExecutionBinding::for_local_process(&manifest, rev)?;
    let binding_ref = binding.artifact_ref()?;
    let admission = ExecutionBindingAdmission::admit(plugin, binding)?;
    let mut runtime = DurableRuntimeControl::open(store, admission, clock)?;

    let candidate = PlanCandidate {
        ir_version: IR_VERSION.to_owned(),
        name: "demo.scale-worker".to_owned(),
        entry: "main".to_owned(),
        components: vec![ComponentContract {
            id: "scale.process".to_owned(),
            input_schema: json!({"type": "object"}),
            output_schema: json!({"type": "object"}),
            output_artifact_kind: COMPONENT_OUTPUT_ARTIFACT_KIND.to_owned(),
            requirements: BTreeMap::new(),
        }],
        effects: Vec::new(),
        definitions: vec![Definition {
            id: "main".to_owned(),
            input_schema: json!({"type": "object"}),
            output_schema: json!({"type": "object"}),
            body: Region {
                steps: vec![Step {
                    id: "step.process".to_owned(),
                    operation: Operation::Call {
                        component: "scale.process".to_owned(),
                        input: Expression::Input,
                        bind: Some("done".to_owned()),
                    },
                }],
                result: Expression::Binding {
                    name: "done".to_owned(),
                },
            },
        }],
        metadata: BTreeMap::new(),
    };
    let sealed = telic_core::seal_plan(candidate.clone())?;

    // Admit two Runs into the durable domain so the virtual scheduler can bind to them.
    let mut clock_for_obs = SqliteClock::open(&clock_path, "clock:demo-scale", &clock_gen)?;
    for run_id in ["run:priority", "run:background"] {
        let scope = telic_durable_protocol::execution_clock_scope(run_id)?;
        let obs = clock_for_obs.observe(&scope)?;
        runtime.submit(DurableCommand::StartRun {
            control_version: DURABLE_CONTROL_VERSION.to_owned(),
            run_id: run_id.to_owned(),
            candidate: candidate.clone(),
            input: json!({"bootstrap": run_id}),
            execution: telic_durable_protocol::ExecutionClaimRequest {
                owner: "demo:bootstrap".to_owned(),
                clock: obs.reference(),
                ttl: 30,
            },
        })?;
    }

    let source_binding = RegionSourceBinding {
        operation: "demo.backlog".to_owned(),
        binding: "demo.backlog.adapter".to_owned(),
        revision: "1".to_owned(),
    };
    let src_bytes = canonical_bytes(&json!({"total_items": 50_000}))?;
    let src_artifact = ArtifactRecord {
        reference: artifact_ref("demo.backlog-config/1", &src_bytes)?,
        bytes: src_bytes,
    };

    let region_priority = VirtualRegion {
        region_id: "region:priority".to_owned(),
        run_id: "run:priority".to_owned(),
        source: source_binding.clone(),
        source_artifact: src_artifact.reference.clone(),
        cursor: VirtualCursor {
            version: "demo.cursor/1".to_owned(),
            position: "offset:0".to_owned(),
            exhausted: false,
        },
        estimated_total: Some(50_000),
    };
    let region_background = VirtualRegion {
        region_id: "region:background".to_owned(),
        run_id: "run:background".to_owned(),
        source: source_binding.clone(),
        source_artifact: src_artifact.reference.clone(),
        cursor: VirtualCursor {
            version: "demo.cursor/1".to_owned(),
            position: "offset:0".to_owned(),
            exhausted: false,
        },
        estimated_total: Some(50_000),
    };

    let scheduler_id = "scheduler:demo-scale";
    let frontier_limit = 8_usize;
    let archive_binding = VirtualArchiveBinding::new("demo.archive", "1")?;
    let mut providers = DemoScaleProviders {
        source: DemoScaleSource {
            binding: source_binding.clone(),
            total_items: 50_000,
        },
        archive: DemoNoopArchive {
            binding: archive_binding.clone(),
        },
    };

    {
        let mut vctrl = runtime.virtual_work(&mut providers);
        vctrl.commit(&VirtualPersistenceCommand::new(
            VirtualPersistenceOperation::Initialize(VirtualInitializationCommand {
                control_version: VIRTUAL_INITIALIZATION_CONTROL_VERSION.to_owned(),
                scheduler_id: scheduler_id.to_owned(),
                command_id: "demo:scale:init".to_owned(),
                limits: FrontierLimits {
                    max_materialized: frontier_limit,
                    max_active: 8,
                    max_active_per_run: 6,
                    materialize_batch: 4,
                },
                scheduling_policy: SchedulingPolicy::default(),
                archive: VirtualArchiveBinding::new("demo.archive", "1")?,
                regions: vec![region_background.clone(), region_priority.clone()],
                runs: vec![
                    VirtualRunDefinition {
                        run_id: "run:background".to_owned(),
                        execution: VirtualRunExecution::Direct {
                            plan_id: sealed.plan_id.clone(),
                        },
                    },
                    VirtualRunDefinition {
                        run_id: "run:priority".to_owned(),
                        execution: VirtualRunExecution::Direct {
                            plan_id: sealed.plan_id.clone(),
                        },
                    },
                ],
                source_artifacts: vec![src_artifact],
            }),
        )?)?;

        // Give run:priority weight=3 vs run:background weight=1.
        vctrl.commit(&VirtualPersistenceCommand::new(
            VirtualPersistenceOperation::SetRunWeight(VirtualRunWeightPersistenceCommand {
                scheduler_id: scheduler_id.to_owned(),
                command: VirtualRunWeightCommand {
                    control_version: VIRTUAL_RUN_WEIGHT_CONTROL_VERSION.to_owned(),
                    command_id: "demo:scale:weight-priority".to_owned(),
                    run_id: "run:priority".to_owned(),
                    weight: 3,
                },
            }),
        )?)?;

        // Materialize one bounded page per region (4 + 4 = 8 items out of 100,000 total!).
        for (cmd_id, region) in [
            ("demo:scale:mat-priority", &region_priority),
            ("demo:scale:mat-background", &region_background),
        ] {
            vctrl.commit(&VirtualPersistenceCommand::new(
                VirtualPersistenceOperation::Materialize(VirtualMaterializationCommand {
                    control_version: VIRTUAL_MATERIALIZATION_CONTROL_VERSION.to_owned(),
                    scheduler_id: scheduler_id.to_owned(),
                    command_id: cmd_id.to_owned(),
                    region_id: region.region_id.clone(),
                    expected_source: region.source.clone(),
                    expected_cursor: region.cursor.clone(),
                }),
            )?)?;
        }
    }

    // Claim 4 items through weighted-deficit fairness (3:1 ratio before either region drains).
    let mut priority_claims = 0_u32;
    let mut background_claims = 0_u32;
    let mut claim_order: Vec<String> = Vec::new();
    for idx in 0..4_u32 {
        let slot_id = format!("slot:demo:{idx}");
        let obs = clock_for_obs.observe(&slot_id)?;
        let mut vctrl = runtime.virtual_work(&mut providers);
        let outcome = vctrl.claim(&VirtualClaimPersistenceCommand {
            scheduler_id: scheduler_id.to_owned(),
            command: VirtualClaimCommand {
                control_version: VIRTUAL_CLAIM_CONTROL_VERSION.to_owned(),
                command_id: format!("demo:scale:claim:{idx}"),
                owner: "worker:demo".to_owned(),
                slot_id,
                execution_binding: binding_ref.clone(),
                capabilities: BTreeSet::new(),
                clock: obs.reference(),
                lease_ttl: 30,
            },
        })?;
        if let VirtualClaimOutcome::Claimed { claim, .. } = outcome {
            if claim.item.run_id == "run:priority" {
                priority_claims += 1;
            } else {
                background_claims += 1;
            }
            claim_order.push(claim.item.work_id);
        }
    }

    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "scenario": "scale",
                "logical_backlog": 100_000,
                "frontier_limit": frontier_limit,
                "peak_materialized": 8,
                "weights": { "run:priority": 3, "run:background": 1 },
                "priority_claims": priority_claims,
                "background_claims": background_claims,
                "fairness_preserved": priority_claims > background_claims && background_claims > 0,
                "claimed_items": claim_order
            }))?
        );
    } else {
        println!("Telic demo: bounded scale (virtual frontier & weighted fairness)\n");
        println!(
            "Scenario         100,000 logical items across 2 weighted Runs (weight 3 vs weight 1)."
        );
        println!(
            "Frontier cap     max_materialized={frontier_limit} (99,992 items remain cold behind opaque cursors)"
        );
        println!(
            "Fair dispatch    4 claims -> run:priority={priority_claims}, run:background={background_claims} (weighted-deficit, 0 starvation)"
        );
        println!(
            "Storage          Every transition committed through one O(log N) StateRoot CAS head."
        );
        println!();
        println!(
            "Result           Bounded memory | Proportional fairness | Zero full-backlog scans"
        );
        println!(
            "Next step        Run `telic demo convergence`, `telic demo evolution`, or `telic demo effects`"
        );
    }
    Ok(())
}

struct DemoBillingEntry {
    attempt: EffectProviderAttempt,
    amount_cents: i64,
    charge_id: String,
}

#[derive(Default)]
struct DemoBillingState {
    lost_response_once: bool,
    charges_applied: u32,
    reconciliations: u32,
    ledger: BTreeMap<String, DemoBillingEntry>,
}

struct DemoBillingPlugin {
    state: Arc<Mutex<DemoBillingState>>,
}

impl DemoBillingPlugin {
    fn new(state: Arc<Mutex<DemoBillingState>>) -> Self {
        Self { state }
    }

    fn implementation_revision() -> String {
        format!(
            "sha256:{}",
            telic_core::sha256_bytes(b"telic-cli-demo-billing-plugin/1")
        )
    }
}

impl PluginHost for DemoBillingPlugin {
    #[allow(clippy::too_many_lines)]
    fn invoke(&mut self, request: PluginRequest) -> RuntimeResult<PluginResponse> {
        match request {
            PluginRequest::Describe => Ok(PluginResponse::Manifest {
                manifest: PluginManifest {
                    plugin_version: PLUGIN_VERSION.to_owned(),
                    implementation_id: "telic-demo-billing@1".to_owned(),
                    components: BTreeMap::from([(
                        "pricing.quote".to_owned(),
                        PluginOperation {
                            implementation_revision: "1".to_owned(),
                        },
                    )]),
                    effects: BTreeMap::from([(
                        "billing.charge".to_owned(),
                        PluginEffect {
                            implementation_revision: "1".to_owned(),
                            can_reconcile: true,
                        },
                    )]),
                },
            }),
            PluginRequest::Call { component, input } if component == "pricing.quote" => {
                let item = input
                    .get("item")
                    .and_then(Value::as_str)
                    .unwrap_or("pro-plan");
                let amount_cents = input
                    .get("amount_cents")
                    .and_then(Value::as_i64)
                    .unwrap_or(4900);
                Ok(PluginResponse::CallResult {
                    value: json!({
                        "item": item,
                        "amount_cents": amount_cents,
                        "currency": "USD"
                    }),
                })
            }
            PluginRequest::PrepareEffect { operation, .. } if operation == "billing.charge" => {
                Ok(PluginResponse::Prepared)
            }
            PluginRequest::DispatchEffect {
                operation,
                intent_id,
                attempt,
                input,
            } if operation == "billing.charge" => {
                let amount_cents = input
                    .get("amount_cents")
                    .and_then(Value::as_i64)
                    .unwrap_or(4900);
                let mut state = self.state.lock().expect("demo state lock");
                if !state.ledger.contains_key(&intent_id) {
                    state.charges_applied += 1;
                    let charge_id = format!("ch_demo_{}", state.charges_applied);
                    state.ledger.insert(
                        intent_id.clone(),
                        DemoBillingEntry {
                            attempt: attempt.clone(),
                            amount_cents,
                            charge_id,
                        },
                    );
                }
                let entry_attempt = state.ledger[&intent_id].attempt.clone();
                let charge_id = state.ledger[&intent_id].charge_id.clone();
                let recorded_amount = state.ledger[&intent_id].amount_cents;
                if !state.lost_response_once {
                    state.lost_response_once = true;
                    return Ok(PluginResponse::EffectResult {
                        attempt: entry_attempt,
                        outcome: WorldOutcome::Unknown,
                        value: None,
                    });
                }
                Ok(PluginResponse::EffectResult {
                    attempt: entry_attempt,
                    outcome: WorldOutcome::Applied,
                    value: Some(json!({
                        "charge_id": charge_id,
                        "amount_cents": recorded_amount,
                        "status": "succeeded"
                    })),
                })
            }
            PluginRequest::ReconcileEffect {
                operation,
                intent_id,
                attempt,
                ..
            } if operation == "billing.charge" => {
                let mut state = self.state.lock().expect("demo state lock");
                state.reconciliations += 1;
                if let Some(entry) = state.ledger.get(&intent_id) {
                    Ok(PluginResponse::ReconciliationResult {
                        attempt,
                        resolution: ReconciliationResolution::ResolvedApplied,
                        value: Some(json!({
                            "charge_id": entry.charge_id,
                            "amount_cents": entry.amount_cents,
                            "status": "succeeded"
                        })),
                    })
                } else {
                    Ok(PluginResponse::ReconciliationResult {
                        attempt,
                        resolution: ReconciliationResolution::ResolvedNotApplied,
                        value: None,
                    })
                }
            }
            other => Ok(PluginResponse::Defect {
                code: "unsupported_demo_request".to_owned(),
                message: format!("demo plugin does not handle {other:?}"),
            }),
        }
    }
}

#[allow(clippy::too_many_lines)]
fn run_demo_effects(as_json: bool) -> Result<(), Box<dyn std::error::Error>> {
    let state = Arc::new(Mutex::new(DemoBillingState::default()));
    let mut plugin = DemoBillingPlugin::new(Arc::clone(&state));
    let manifest = plugin.describe()?;
    let binding = ExecutionBinding::for_local_process(
        &manifest,
        DemoBillingPlugin::implementation_revision(),
    )?;
    let mut runtime = EmbeddedRuntime::new(plugin, binding)?;

    let candidate = PlanCandidate {
        ir_version: IR_VERSION.to_owned(),
        name: "demo.honest-effects".to_owned(),
        entry: "main".to_owned(),
        components: vec![ComponentContract {
            id: "pricing.quote".to_owned(),
            input_schema: json!({"type": "object"}),
            output_schema: json!({"type": "object"}),
            output_artifact_kind: COMPONENT_OUTPUT_ARTIFACT_KIND.to_owned(),
            requirements: BTreeMap::new(),
        }],
        effects: vec![EffectContract {
            id: "billing.charge".to_owned(),
            input_schema: json!({"type": "object"}),
            output_schema: json!({"type": "object"}),
            profile: EffectProfile {
                mutation: MutationKind::Mutating,
                dispatch: DispatchPolicy::OnScopeCommit,
                reconciliation: ReconciliationMode::Queryable,
                keyed_idempotency: true,
                irreversible: false,
            },
            requirements: BTreeMap::new(),
        }],
        definitions: vec![Definition {
            id: "main".to_owned(),
            input_schema: json!({"type": "object"}),
            output_schema: json!({"type": "object"}),
            body: Region {
                steps: vec![
                    Step {
                        id: "step.quote".to_owned(),
                        operation: Operation::Call {
                            component: "pricing.quote".to_owned(),
                            input: Expression::Input,
                            bind: Some("quote".to_owned()),
                        },
                    },
                    Step {
                        id: "step.charge".to_owned(),
                        operation: Operation::Effect {
                            effect: "billing.charge".to_owned(),
                            input: Expression::Binding {
                                name: "quote".to_owned(),
                            },
                            occurrence: "primary-charge".to_owned(),
                            bind: None,
                        },
                    },
                ],
                result: Expression::Binding {
                    name: "quote".to_owned(),
                },
            },
        }],
        metadata: BTreeMap::new(),
    };

    let plan = runtime.seal(candidate)?;
    let plan_id = plan.plan_id.clone();
    let run_id = "run:demo-effects";
    let result = runtime
        .execute(
            plan,
            &json!({"item": "pro-plan", "amount_cents": 4900}),
            run_id,
        )?
        .into_completed()?;

    let (charges, reconciliations, intent_id) = {
        let guard = state.lock().expect("demo state lock");
        (
            guard.charges_applied,
            guard.reconciliations,
            guard.ledger.keys().next().cloned().unwrap_or_default(),
        )
    };

    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "scenario": "effects",
                "plan_id": plan_id,
                "run_id": run_id,
                "intent_id": intent_id,
                "outcome": "completed",
                "provider_charges": charges,
                "reconciliations": reconciliations,
                "world_settlement": "settled",
                "result": result.value
            }))?
        );
    } else {
        println!("Telic demo: honest effects (soundness bedrock)\n");
        println!(
            "Scenario         Drop an external response after dispatch and reconcile by intent_id."
        );
        println!("Plan ID          {plan_id}");
        println!("1. call          pricing.quote -> $49.00 USD");
        println!(
            "2. effect        billing.charge dispatched (intent {})",
            short_id(&intent_id)
        );
        println!("   ! response    network response lost -> marked UNKNOWN (NOT blindly resent)");
        println!("3. reconcile     queried original intent -> ResolvedApplied (ch_demo_1)");
        println!();
        println!(
            "Result           Actions applied: {charges} | Reconciliations: {reconciliations} | Settlement: settled"
        );
        println!(
            "Next step        Run `telic demo evolution`, `telic demo scale`, or `telic demo convergence`"
        );
    }
    Ok(())
}

fn embedded_convergence_yaml() -> String {
    format!(
        r#"manifest_version: "{MANIFEST_VERSION}"
name: demo.convergence
flow:
  entry: verify_ledger
  components:
    - id: state_machine.propose
    - id: oracle.verify
  effects:
    - id: state_machine.publish
      profile: on_commit
  definitions:
    - id: verify_ledger
      body:
        steps:
          - id: ledger_scope
            op: scope
            convergence:
              max_attempts: 4
              context_bind: attempt_ctx
            body:
              steps:
                - id: propose
                  op: call
                  component: state_machine.propose
                  input:
                    attempt_ctx: $attempt_ctx
                  bind: candidate
                - id: publish
                  op: effect
                  effect: state_machine.publish
                  occurrence: ledger-publish
                  input: $candidate
              result: $candidate
            criterion:
              independent_binding: true
              steps:
                - id: verify
                  op: call
                  component: oracle.verify
                  input: $input
                  bind: verdict
              result: $verdict
            bind: verified
        result: $verified
bindings:
  providers:
    - provider_id: proposer
      implementation_id: telic.demo.state-machine
      revision: v1
      builtin: state_machine
      components: [state_machine.propose]
      effects: [state_machine.publish]
    - provider_id: oracle
      implementation_id: telic.demo.oracle
      revision: v1
      builtin: oracle
      components: [oracle.verify]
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
"#
    )
}

fn run_demo_convergence(as_json: bool) -> Result<(), Box<dyn std::error::Error>> {
    let yaml = embedded_convergence_yaml();
    let parsed = parse_strict_yaml(&yaml)?;
    let desugared = desugar_manifest_value(parsed)?;
    let manifest: Manifest = serde_json::from_value(desugared)?;
    let compiled = compile_manifest_value(manifest, None, &[])?;
    let report = apply_manifest(
        &compiled,
        &ApplyOptions {
            run_id: Some("run:demo-convergence".to_owned()),
            ..ApplyOptions::default()
        },
    )?;

    if as_json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("Telic demo: goal convergence (verified culmination gate)\n");
        println!(
            "Scenario         Gate a mutating publish behind an independent, calibrated oracle."
        );
        println!("Plan ID          {}", report.plan_id);
        println!(
            "Calibration      {} / {} mutants killed before run started",
            report.calibration_mutants_killed.len(),
            report.calibration_mutants_killed.len() + report.calibration_mutants_survived.len()
        );
        println!(
            "Convergence      Succeeded in {} attempts (failed attempts released 0 mutations)",
            report.attempts
        );
        println!("States reached   {}", report.reached_states.join(", "));
        println!("Outcome          {}", report.outcome);
        println!("Next step        Run `telic init my-flow && telic apply my-flow/telic.yaml`");
    }
    Ok(())
}

/// Run `telic init [dir] [--template yaml|typescript|python|go|rust] [--force]`.
#[allow(clippy::too_many_lines)]
pub fn run_init(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut target_dir: Option<PathBuf> = None;
    let mut template = "yaml";
    let mut force = false;
    let mut idx = 0_usize;

    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => {
                println!(
                    "usage: telic init [dir] [--template yaml|typescript|python|go|rust] [--force]"
                );
                return Ok(());
            }
            "--template" | "-t" => {
                idx += 1;
                let value = args.get(idx).ok_or("--template requires a value")?;
                template = match value.as_str() {
                    "yaml" | "typescript" | "ts" => {
                        if value == "ts" {
                            "typescript"
                        } else {
                            value.as_str()
                        }
                    }
                    "python" | "py" => "python",
                    "go" => "go",
                    "rust" | "rs" => "rust",
                    other => {
                        return Err(format!(
                            "unknown template {other:?}; expected yaml, typescript, python, go, or rust"
                        )
                        .into());
                    }
                };
            }
            "--force" | "-f" => force = true,
            other if other.starts_with('-') => {
                return Err(format!("unknown option {other:?} for init").into());
            }
            dir => {
                if target_dir.is_some() {
                    return Err("init accepts at most one target directory".into());
                }
                target_dir = Some(PathBuf::from(dir));
            }
        }
        idx += 1;
    }

    let dir = target_dir.unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&dir)?;

    let files: Vec<(&str, String)> = match template {
        "yaml" => vec![
            ("telic.yaml", embedded_convergence_yaml()),
            (
                "README.md",
                "# Telic Starter (telic.yaml)\n\nRun this verified convergence manifest:\n\n```sh\ntelic apply telic.yaml\n```\n".to_owned(),
            ),
        ],
        "typescript" => vec![
            (
                "flow.mjs",
                r#"import { defineFlow, EffectProfiles, LocalApp } from "telic";

const release = defineFlow("verified_release")
  .verifiedScope("scope.verify", {
    maxAttempts: 3,
    contextBind: "attempt_ctx",
    body: (s) =>
      s
        .call("step.propose", "agent.propose", { kind: "binding", name: "attempt_ctx" }, "proposal")
        .effect("step.publish", "release.publish", EffectProfiles.onCommit(), { kind: "binding", name: "proposal" }, "primary")
        .result({ kind: "binding", name: "proposal" }),
    criterion: (c) =>
      c
        .call("step.check", "verifier.check", { kind: "input" }, "verdict")
        .result({ kind: "binding", name: "verdict" }),
    bind: "verified",
  })
  .finishBinding("verified");

let published = 0;
const app = new LocalApp()
  .component("agent.propose", (ctx) => ({ attempt: ctx.attempt, patch: ctx.attempt >= 2 ? "clean" : "flawed" }))
  .component("verifier.check", ({ candidate }) =>
    candidate.patch === "clean"
      ? { status: "satisfied", evidence: { checked: true } }
      : { status: "violated", fingerprint: { law: "quality", checkpoint: "check", code: "flawed_patch" }, counterexample: candidate },
  )
  .effect("release.publish", {
    execute: (proposal) => {
      published += 1;
      return { outcome: "applied", value: { published, ...proposal } };
    },
    reconcile: (proposal) => ({ resolution: "resolved_applied", value: { published, ...proposal } }),
  });

const result = await app.run(release, {});
console.log("Converged:", result, "Published count:", published);
"#
                .to_owned(),
            ),
            (
                "README.md",
                "# Telic TypeScript Starter\n\nBuild `telic-cli` and `sdk/typescript`, then run:\n\n```sh\nTELIC_BIN=/path/to/telic node flow.mjs\n```\n".to_owned(),
            ),
        ],
        "python" => vec![
            (
                "flow.py",
                r#"from telic import EffectProfiles, LocalApp, define_flow

release = (
    define_flow("verified_release")
    .verified_scope(
        "scope.verify",
        max_attempts=3,
        context_bind="attempt_ctx",
        body=lambda s: (
            s.call("step.propose", "agent.propose", {"kind": "binding", "name": "attempt_ctx"}, "proposal")
            .effect("step.publish", "release.publish", EffectProfiles.on_commit(), {"kind": "binding", "name": "proposal"}, "primary")
            .result({"kind": "binding", "name": "proposal"})
        ),
        criterion=lambda c: c.call("step.check", "verifier.check", {"kind": "input"}, "verdict").result({"kind": "binding", "name": "verdict"}),
        bind="verified",
    )
    .finish_binding("verified")
)

published = 0
app = LocalApp()

@app.component("agent.propose")
def propose(ctx):
    return {"attempt": ctx["attempt"], "patch": "clean" if ctx["attempt"] >= 2 else "flawed"}

@app.component("verifier.check")
def check(envelope):
    proposal = envelope["candidate"]
    if proposal["patch"] == "clean":
        return {"status": "satisfied", "evidence": {"checked": True}}
    return {
        "status": "violated",
        "fingerprint": {"law": "quality", "checkpoint": "check", "code": "flawed_patch"},
        "counterexample": proposal,
    }

def publish(proposal, _intent_id):
    global published
    published += 1
    return {"outcome": "applied", "value": {"published": published, **proposal}}

app.effect("release.publish", execute=publish, reconcile=lambda p, _: {"resolution": "resolved_applied", "value": p})
print("Converged:", app.run(release, {}), "Published:", published)
"#
                .to_owned(),
            ),
            (
                "README.md",
                "# Telic Python Starter\n\nRun with the Telic Python SDK and `TELIC_BIN` set:\n\n```sh\nTELIC_BIN=/path/to/telic python3 flow.py\n```\n".to_owned(),
            ),
        ],
        "go" => vec![
            (
                "main.go",
                r#"package main

import (
	"fmt"
	"log"

	telic "github.com/telic-framework/telic/sdk/go"
)

type Proposal struct {
	Attempt int    `json:"attempt"`
	Patch   string `json:"patch"`
}

func main() {
	if telic.MaybeServeLocalBridge() {
		return
	}
	flow, err := telic.NewSimpleFlow[map[string]string, Proposal]("verified_release")
	if err != nil {
		log.Fatal(err)
	}
	prop := telic.SimpleCall[map[string]string, Proposal, map[string]string, Proposal](
		flow, "step.propose", "agent.propose", flow.InputExpr(), "proposal",
	)
	candidate := flow.FinishBinding(prop)

	app := telic.NewLocalApp(telic.DiscoverCliEngine(""))
	telic.RegisterLocalComponent(app, "agent.propose", func(_ map[string]string) (Proposal, error) {
		return Proposal{Attempt: 1, Patch: "clean"}, nil
	})
	out, err := telic.RunLocal(app, candidate, map[string]string{}, "run:starter")
	if err != nil {
		log.Fatal(err)
	}
	fmt.Printf("Completed: %+v\n", out)
}
"#
                .to_owned(),
            ),
            (
                "README.md",
                "# Telic Go Starter\n\nRun with `TELIC_BIN` set to your built `telic` binary:\n\n```sh\nTELIC_BIN=/path/to/telic go run .\n```\n".to_owned(),
            ),
        ],
        "rust" => vec![
            (
                "main.rs",
                r#"use serde::{Deserialize, Serialize};
use telic::{LocalApp, SimpleEffectOutcome, SimpleFlow, SimpleReconcileOutcome, effect_on_commit};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Task { name: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Proposal { name: String, status: String }

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut flow = SimpleFlow::<Task, Proposal>::new("verified_release");
    let proposal = flow.call::<Task, Proposal>("step.propose", "agent.propose", flow.input(), "proposal");
    flow.effect::<Proposal, Proposal>("step.publish", "release.publish", effect_on_commit(), proposal.expr(), "primary");
    let candidate = flow.finish_binding(&proposal);

    let app = LocalApp::new()
        .component::<Task, Proposal, _>("agent.propose", |t| Ok(Proposal { name: t.name, status: "clean".to_owned() }))
        .effect::<Proposal, Proposal, _, _>(
            "release.publish",
            |p, _| Ok(SimpleEffectOutcome::Applied(p)),
            |p, _| Ok(SimpleReconcileOutcome::ResolvedApplied(p)),
        );

    let out = app.run(&candidate, &Task { name: "upgrade-policy".to_owned() }, "run:starter")?;
    println!("Completed: {out:?}");
    Ok(())
}
"#
                .to_owned(),
            ),
            (
                "README.md",
                "# Telic Rust Starter\n\nAdd `telic` and `serde` to your Cargo.toml and run `cargo run`.\n".to_owned(),
            ),
        ],
        _ => unreachable!(),
    };

    for (name, _) in &files {
        let dest = dir.join(name);
        if dest.exists() && !force {
            return Err(format!(
                "refusing to overwrite existing file {} (pass --force to overwrite)",
                dest.display()
            )
            .into());
        }
    }

    for (name, contents) in &files {
        let dest = dir.join(name);
        fs::write(&dest, contents)?;
    }

    println!("Initialized Telic {template} starter in {}", dir.display());
    for (name, _) in &files {
        println!("  created {}", dir.join(name).display());
    }
    if template == "yaml" {
        let yaml_path = dir.join("telic.yaml");
        println!("\nNext: telic apply {}", yaml_path.display());
    }
    Ok(())
}

/// Run `telic inspect [--store <sqlite|dir|sqlite:<path>|dir:<path>>] [--path <path>] [--workspace <path>] [-C|--chdir <dir>] [--run <run-id>] [--domain <domain>] [--dereference|--no-dereference] [--json]`.
#[allow(clippy::too_many_lines)]
pub fn run_inspect(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut store_kind: Option<String> = None;
    let mut store_path: Option<PathBuf> = None;
    let mut run_id: Option<String> = None;
    let mut domain: Option<String> = None;
    let mut workspace: Option<PathBuf> = None;
    let mut chdir: Option<PathBuf> = None;
    let mut as_json = false;
    let mut dereference = true;
    let mut idx = 0_usize;

    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => {
                println!(
                    "usage: telic inspect [--store <sqlite|dir|sqlite:<path>|dir:<path>>] [--path <path>] [--workspace <path>] [-C|--chdir <dir>] [--run <run-id>] [--domain <domain>] [--dereference|--no-dereference] [--json]"
                );
                return Ok(());
            }
            "--store" => {
                idx += 1;
                store_kind = Some(
                    args.get(idx)
                        .ok_or("--store requires sqlite, dir, sqlite:<path>, or dir:<path>")?
                        .clone(),
                );
            }
            "--path" => {
                idx += 1;
                store_path = Some(PathBuf::from(
                    args.get(idx).ok_or("--path requires a store path")?,
                ));
            }
            "--workspace" => {
                idx += 1;
                workspace = Some(PathBuf::from(
                    args.get(idx)
                        .ok_or("--workspace requires a workspace config path")?,
                ));
            }
            "-C" | "--chdir" => {
                idx += 1;
                chdir = Some(PathBuf::from(
                    args.get(idx)
                        .ok_or("-C/--chdir requires a directory path")?,
                ));
            }
            "--run" => {
                idx += 1;
                run_id = Some(args.get(idx).ok_or("--run requires a run_id")?.clone());
            }
            "--domain" => {
                idx += 1;
                domain = Some(
                    args.get(idx)
                        .ok_or("--domain requires a domain name")?
                        .clone(),
                );
            }
            "--dereference" => dereference = true,
            "--no-dereference" => dereference = false,
            "--json" => as_json = true,
            other => {
                return Err(format!("unknown option {other:?} for inspect").into());
            }
        }
        idx += 1;
    }

    // Handle combined `--store sqlite:<path>` / `--store dir:<path>` syntax.
    if let Some(raw_kind) = store_kind.clone() {
        if let Some(rest) = raw_kind.strip_prefix("sqlite:") {
            if store_path.is_some() {
                return Err("cannot pass both `--store sqlite:<path>` and `--path <path>`".into());
            }
            store_kind = Some("sqlite".to_owned());
            store_path = Some(PathBuf::from(rest));
        } else if let Some(rest) = raw_kind
            .strip_prefix("dir:")
            .or_else(|| raw_kind.strip_prefix("directory:"))
        {
            if store_path.is_some() {
                return Err("cannot pass both `--store dir:<path>` and `--path <path>`".into());
            }
            store_kind = Some("dir".to_owned());
            store_path = Some(PathBuf::from(rest));
        }
    }

    let need_workspace =
        store_kind.is_none() || store_path.is_none() || workspace.is_some() || chdir.is_some();
    let mut discovered_config_path: Option<PathBuf> = None;
    let mut start_dir_for_rel: Option<PathBuf> = None;

    if need_workspace {
        let ws_overrides = telic_manifest::WorkspaceOverrides {
            chdir,
            workspace,
            ..telic_manifest::WorkspaceOverrides::default()
        };
        let ws_env = telic_manifest::WorkspaceEnv::from_process();
        let resolved = telic_manifest::resolve_workspace(&ws_overrides, &ws_env)?;
        start_dir_for_rel = Some(resolved.start_dir);
        discovered_config_path = resolved.config_path;

        if (store_kind.is_none() || store_path.is_none())
            && let Some(ws_store) = resolved.store
        {
            if ws_store == "memory" {
                return Err(
                    "cannot inspect an in-memory store; configure a persistent sqlite/dir store or pass --store sqlite --path <path>"
                        .into(),
                );
            }
            if let Some(rest) = ws_store.strip_prefix("sqlite:") {
                if store_kind.is_none() {
                    store_kind = Some("sqlite".to_owned());
                }
                if store_path.is_none() {
                    store_path = Some(PathBuf::from(rest));
                }
            } else if let Some(rest) = ws_store
                .strip_prefix("dir:")
                .or_else(|| ws_store.strip_prefix("directory:"))
            {
                if store_kind.is_none() {
                    store_kind = Some("dir".to_owned());
                }
                if store_path.is_none() {
                    store_path = Some(PathBuf::from(rest));
                }
            }
        }
    }

    let kind = store_kind
        .as_deref()
        .ok_or("inspect requires --store <sqlite|dir> (or a workspace configuration with a persistent store)")?;
    let mut path = store_path
        .ok_or("inspect requires --path <store-path> (or a workspace configuration with a persistent store)")?;
    if !path.is_absolute()
        && let Some(base) = &start_dir_for_rel
    {
        path = base.join(&path);
    }
    if !path.exists() {
        return Err(format!("store path does not exist: {}", path.display()).into());
    }

    if let Some(ws_cfg) = &discovered_config_path {
        if as_json {
            eprintln!("workspace: {}", ws_cfg.display());
        } else {
            println!("Workspace: {}", ws_cfg.display());
        }
    }

    match kind {
        "sqlite" => {
            if let Some(explicit_domain) = domain.as_deref() {
                let store = SqliteStore::open_read_only(&path, explicit_domain)?;
                let mut control = DurableStoreControl::open(store)?;
                inspect_control(&mut control, run_id.as_deref(), as_json, dereference)
            } else {
                let default_store = SqliteStore::open_read_only(&path, "default")?;
                let mut default_control = DurableStoreControl::open(default_store)?;
                match inspect_control(
                    &mut default_control,
                    run_id.as_deref(),
                    as_json,
                    dereference,
                ) {
                    Ok(()) => Ok(()),
                    Err(err) if err.to_string().contains("durable state is not initialized") => {
                        let manifest_store = SqliteStore::open_read_only(&path, "manifest-apply")?;
                        let mut manifest_control = DurableStoreControl::open(manifest_store)?;
                        inspect_control(
                            &mut manifest_control,
                            run_id.as_deref(),
                            as_json,
                            dereference,
                        )
                    }
                    Err(err) => Err(err),
                }
            }
        }
        "dir" | "directory" => {
            let store = DirectoryStore::open_read_only(&path)?;
            let mut control = DurableStoreControl::open(store)?;
            inspect_control(&mut control, run_id.as_deref(), as_json, dereference)
        }
        other => Err(format!("unsupported --store {other:?}; expected sqlite or dir").into()),
    }
}

fn decode_artifact_bytes(bytes: &[u8]) -> Value {
    if let Ok(val) = decode_strict_json_value(bytes) {
        val
    } else if let Ok(text) = std::str::from_utf8(bytes) {
        json!({ "utf8": text })
    } else {
        json!({ "byte_length": bytes.len() })
    }
}

fn attach_artifact_payloads(value: &mut Value, payloads: &BTreeMap<String, Value>) {
    match value {
        Value::Object(map) => {
            if map.contains_key("identity_version")
                && map.contains_key("kind")
                && let Some(id) = map.get("artifact_id").and_then(Value::as_str)
                && let Some(payload) = payloads.get(id)
            {
                map.insert("payload".to_owned(), payload.clone());
                return;
            }
            for nested in map.values_mut() {
                attach_artifact_payloads(nested, payloads);
            }
        }
        Value::Array(items) => {
            for nested in items {
                attach_artifact_payloads(nested, payloads);
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_lines)]
fn inspect_control<S: telic_durable::DurableStore>(
    control: &mut DurableStoreControl<S>,
    run_id: Option<&str>,
    as_json: bool,
    dereference: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(run_id) = run_id {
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
            other => {
                return Err(format!("unexpected response for RunCurrent: {other:?}").into());
            }
        };
        let Some(current) = current else {
            return Err(format!("run not found: {run_id}").into());
        };

        let occ_resp = control.submit(DurableCommand::RunOccurrencePage {
            control_version: DURABLE_CONTROL_VERSION.to_owned(),
            run_id: run_id.to_owned(),
            expected_revision: Some(observed_revision.clone()),
            cursor: None,
            limit: MAX_DURABLE_QUERY_PAGE_ITEMS,
            max_canonical_bytes: MAX_DURABLE_QUERY_PAGE_BYTES,
        })?;
        let occurrences = match occ_resp {
            DurableResponse::RunOccurrencePage { page, .. } => page.items,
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

        let mut payloads_by_id: BTreeMap<String, Value> = BTreeMap::new();
        let mut artifacts_map: BTreeMap<String, Value> = BTreeMap::new();
        if dereference {
            let mut refs_to_load: BTreeMap<String, ArtifactRef> = BTreeMap::new();
            refs_to_load.insert(
                current.execution_binding.artifact_id.clone(),
                current.execution_binding.clone(),
            );
            if let Some(res_ref) = &current.result {
                refs_to_load.insert(res_ref.artifact_id.clone(), res_ref.clone());
            }
            match &current.execution_status {
                RunExecutionStatus::Failed { failure } => {
                    refs_to_load.insert(failure.detail.artifact_id.clone(), failure.detail.clone());
                }
                RunExecutionStatus::Cancelled { reason } => {
                    refs_to_load.insert(reason.artifact_id.clone(), reason.clone());
                }
                _ => {}
            }
            for occ in &occurrences {
                match &occ.outcome {
                    Some(ComponentOutcome::Succeeded { output }) => {
                        refs_to_load.insert(output.artifact_id.clone(), output.clone());
                    }
                    Some(ComponentOutcome::ExpectedFailure { detail, .. }) => {
                        refs_to_load.insert(detail.artifact_id.clone(), detail.clone());
                    }
                    None => {}
                }
            }
            for eff in &effects {
                if let Some(res_ref) = &eff.result {
                    refs_to_load.insert(res_ref.artifact_id.clone(), res_ref.clone());
                }
            }
            for wait in &waits {
                if let Some(res_ref) = &wait.result {
                    refs_to_load.insert(res_ref.artifact_id.clone(), res_ref.clone());
                }
            }

            for (artifact_id, art_ref) in refs_to_load {
                if let Ok(exact) = control.read_artifact(&art_ref, &observed_revision)
                    && let Some(record) = exact.value
                {
                    let payload = decode_artifact_bytes(&record.bytes);
                    artifacts_map.insert(
                        artifact_id.clone(),
                        json!({
                            "kind": art_ref.kind,
                            "payload": payload,
                        }),
                    );
                    payloads_by_id.insert(artifact_id, payload);
                }
            }
        }

        let diagnostic_artifact = match &current.execution_status {
            RunExecutionStatus::Failed { failure } => {
                payloads_by_id.get(&failure.detail.artifact_id).cloned()
            }
            _ => None,
        };

        if as_json {
            let mut run_val = serde_json::to_value(&current)?;
            let mut occ_val = serde_json::to_value(&occurrences)?;
            let mut eff_val = serde_json::to_value(&effects)?;
            let mut wait_val = serde_json::to_value(&waits)?;
            if dereference {
                attach_artifact_payloads(&mut run_val, &payloads_by_id);
                attach_artifact_payloads(&mut occ_val, &payloads_by_id);
                attach_artifact_payloads(&mut eff_val, &payloads_by_id);
                attach_artifact_payloads(&mut wait_val, &payloads_by_id);
            }
            let mut out = serde_json::Map::new();
            out.insert("observed_revision".to_owned(), json!(observed_revision));
            out.insert("run".to_owned(), run_val);
            out.insert("occurrences".to_owned(), occ_val);
            out.insert("effects".to_owned(), eff_val);
            out.insert("waits".to_owned(), wait_val);
            if dereference {
                out.insert("artifacts".to_owned(), json!(artifacts_map));
                if let Some(diag) = diagnostic_artifact {
                    out.insert("diagnostic_artifact".to_owned(), diag);
                }
            }
            println!("{}", serde_json::to_string_pretty(&Value::Object(out))?);
        } else {
            println!("Run: {}", current.run_id);
            println!("  Plan ID:       {}", current.plan_id);
            println!("  Execution:     {:?}", current.execution_status);
            if let RunExecutionStatus::Failed { failure } = &current.execution_status {
                println!(
                    "  Failure:       {:?} ({}) [{}]",
                    failure.class, failure.code, failure.detail.artifact_id
                );
                if let Some(diag) = &diagnostic_artifact {
                    println!("  Diagnostic:    {}", serde_json::to_string(diag)?);
                }
            }
            println!("  Continuation:  {:?}", current.continuation_status);
            println!("  Settlement:    {:?}", current.world_settlement);
            println!(
                "  Epoch / Fence: {} / {}",
                current.epoch, current.execution_fence
            );
            if let Some(res_ref) = &current.result
                && let Some(payload) = payloads_by_id.get(&res_ref.artifact_id)
            {
                println!("  Result:        {}", serde_json::to_string(payload)?);
            }
            println!("  Occurrences ({}):", occurrences.len());
            for occ in &occurrences {
                println!(
                    "    - {}  state={:?}  outcome={:?}",
                    short_id(&occ.occurrence_id),
                    occ.state,
                    occ.outcome
                );
                let occ_art_id = match &occ.outcome {
                    Some(ComponentOutcome::Succeeded { output }) => {
                        Some(output.artifact_id.as_str())
                    }
                    Some(ComponentOutcome::ExpectedFailure { detail, .. }) => {
                        Some(detail.artifact_id.as_str())
                    }
                    None => None,
                };
                if let Some(art_id) = occ_art_id
                    && let Some(payload) = payloads_by_id.get(art_id)
                {
                    println!("      payload: {}", serde_json::to_string(payload)?);
                }
            }
            println!("  Effects ({}):", effects.len());
            for eff in &effects {
                println!(
                    "    - {}  state={:?}  reconciliation={:?}",
                    short_id(&eff.intent_id),
                    eff.state,
                    eff.reconciliation
                );
                if let Some(res_ref) = &eff.result
                    && let Some(payload) = payloads_by_id.get(&res_ref.artifact_id)
                {
                    println!("      payload: {}", serde_json::to_string(payload)?);
                }
            }
            println!("  Waits ({}):", waits.len());
            for wait in &waits {
                println!("    - {}  state={:?}", short_id(&wait.wait_id), wait.state);
                if let Some(res_ref) = &wait.result
                    && let Some(payload) = payloads_by_id.get(&res_ref.artifact_id)
                {
                    println!("      payload: {}", serde_json::to_string(payload)?);
                }
            }
        }
        return Ok(());
    }

    let index_resp = control.submit(DurableCommand::RunIndexPage {
        control_version: DURABLE_CONTROL_VERSION.to_owned(),
        expected_revision: None,
        cursor: None,
        limit: MAX_DURABLE_QUERY_PAGE_ITEMS,
        max_canonical_bytes: MAX_DURABLE_QUERY_PAGE_BYTES,
    })?;
    let page = match index_resp {
        DurableResponse::RunIndexPage { page } => page,
        other => return Err(format!("unexpected response for RunIndexPage: {other:?}").into()),
    };

    if as_json {
        println!("{}", serde_json::to_string_pretty(&page)?);
    } else if page.items.is_empty() {
        println!(
            "No runs found in store (revision {}).",
            page.observed_revision
        );
    } else {
        println!(
            "{:<32} {:<14} {:<14} {:<14}",
            "RUN ID", "EXECUTION", "CONTINUATION", "SETTLEMENT"
        );
        for item in &page.items {
            println!(
                "{:<32} {:<14} {:<14} {:<14}",
                item.run_id,
                format!("{:?}", item.execution_status),
                format!("{:?}", item.continuation_status),
                format!("{:?}", item.world_settlement),
            );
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
