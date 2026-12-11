//! Human-first CLI commands: `help`, `demo`, `init`, and `inspect`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use telic_core::{
    COMPONENT_OUTPUT_ARTIFACT_KIND, ComponentContract, Definition, DispatchPolicy, EffectContract,
    EffectProfile, Expression, IR_VERSION, MutationKind, Operation, PlanCandidate,
    ReconciliationMode, ReconciliationResolution, Region, Step, WorldOutcome,
};
use telic_directory_store::DirectoryStore;
use telic_durable::{
    DURABLE_CONTROL_VERSION, DurableCommand, DurableResponse, DurableStoreControl,
    MAX_DURABLE_QUERY_PAGE_BYTES, MAX_DURABLE_QUERY_PAGE_ITEMS,
};
use telic_manifest::{
    ApplyOptions, MANIFEST_VERSION, Manifest, apply_manifest, compile_manifest_value,
    desugar_manifest_value, parse_strict_yaml,
};
use telic_runtime::{
    EffectProviderAttempt, EmbeddedRuntime, ExecutionBinding, PLUGIN_VERSION, PluginEffect,
    PluginHost, PluginManifest, PluginOperation, PluginRequest, PluginResponse, RuntimeResult,
};
use telic_store_sqlite::SqliteStore;

/// Print categorized CLI help (exits 0).
pub fn print_help() {
    println!(
        "\
Telic — durable workflows that never blindly retry the real world

GETTING STARTED
  telic demo [crash-reconcile|convergence] [--json]
      Run a 1-second local demonstration (no credentials or setup required).
        crash-reconcile   Lose a payment response after dispatch and reconcile instead of double-charging (default).
        convergence       Reject a flawed candidate (0 released effects), then verify and commit on retry.

  telic init [dir] [--template yaml|typescript|python|go|rust] [--force]
      Scaffold a minimal, immediately runnable Telic starter project.

  telic apply <telic.yaml> [--run-id <id>] [--input <json>]
      Compile, calibrate, and execute a declarative manifest.

  telic inspect --store <sqlite|dir> --path <path> [--run <run-id>] [--domain <domain>] [--json]
      Inspect persisted runs, occurrences, effects, and waits in a readable tree.

ENGINE & PROTOCOL (ADVANCED)
  telic rpc                               Serve strict JSON-RPC over stdio (used by SDKs)
  telic seal --input <candidate.json>     Validate and seal a PlanCandidate into a SealedPlan
  telic verify --plan <plan.json>         Verify a SealedPlan's structure and digest
  telic run --plan <p> --input <i> --plugin-target <t> --run-id <id>
  telic manifest compile <telic.yaml>     Compile a manifest into a sealed Plan and binding
  telic plugin-serve <oracle|worktree-agent>
  telic resource seal --input <candidate.json>
  telic wait-activation verify --input <activation.json>
  telic durable-command verify --input <command.json>
  telic evolution-command verify --input <command.json>
  telic live-evolution-command verify --input <command.json>

Docs: https://telic-seven.vercel.app/docs"
    );
}

/// Run `telic demo [crash-reconcile|convergence] [--json]`.
pub fn run_demo(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut scenario = "crash-reconcile";
    let mut as_json = false;
    let mut idx = 0_usize;
    while idx < args.len() {
        match args[idx].as_str() {
            "--json" => as_json = true,
            "-h" | "--help" => {
                println!(
                    "usage: telic demo [crash-reconcile|convergence] [--json]\n\n\
                     Scenarios:\n\
                       crash-reconcile  Lose a payment response after dispatch and reconcile without double-charging (default).\n\
                       convergence      Gate an effect behind an independent verification criterion with bounded retries."
                );
                return Ok(());
            }
            "crash-reconcile" => scenario = "crash-reconcile",
            "convergence" => scenario = "convergence",
            other => {
                return Err(format!(
                    "unknown demo scenario or option {other:?}; expected crash-reconcile, convergence, or --json"
                )
                .into());
            }
        }
        idx += 1;
    }

    match scenario {
        "crash-reconcile" => run_demo_crash_reconcile(as_json),
        "convergence" => run_demo_convergence(as_json),
        _ => unreachable!(),
    }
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
fn run_demo_crash_reconcile(as_json: bool) -> Result<(), Box<dyn std::error::Error>> {
    let state = Arc::new(Mutex::new(DemoBillingState::default()));
    let mut plugin = DemoBillingPlugin::new(Arc::clone(&state));
    let manifest = plugin.describe()?;
    let binding =
        ExecutionBinding::for_local_process(&manifest, DemoBillingPlugin::implementation_revision())?;
    let mut runtime = EmbeddedRuntime::new(plugin, binding)?;

    let candidate = PlanCandidate {
        ir_version: IR_VERSION.to_owned(),
        name: "demo.checkout".to_owned(),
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
    let run_id = "run:demo-crash-reconcile";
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
                "scenario": "crash-reconcile",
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
        println!("Telic demo: crash-reconcile (honest external effects)\n");
        println!("Scenario         Charge $49.00 for pro-plan; drop the gateway response after dispatch.");
        println!("Plan ID          {plan_id}");
        println!("1. call          pricing.quote -> $49.00 USD");
        println!("2. effect        billing.charge dispatched (intent {})", short_id(&intent_id));
        println!("   ! response    network response lost -> marked UNKNOWN (NOT blindly resent)");
        println!("3. reconcile     queried original intent -> ResolvedApplied (ch_demo_1)");
        println!();
        println!("Naive retry      Would charge the card 2 times ($98.00).");
        println!("Telic result     Charges applied: {charges} | Reconciliations: {reconciliations} | Settlement: settled");
        println!("Next step        Run `telic demo convergence` or `telic init my-flow`");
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
        println!("Telic demo: convergence (verified culmination gate)\n");
        println!("Scenario         Gate a mutating publish behind an independent oracle criterion.");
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
                r#"import {
  defineFlow,
  EffectProfiles,
  LocalApp,
} from "telic";

const checkout = defineFlow("checkout")
  .call("step.quote", "pricing.quote", { kind: "input" }, "quote")
  .effect("step.charge", "billing.charge", EffectProfiles.onCommit(), { kind: "binding", name: "quote" }, "primary")
  .finishBinding("quote");

const charged = new Map();
let dropOnce = true;

const app = new LocalApp()
  .component("pricing.quote", (order) => ({ ...order, total_cents: 4900 }))
  .effect("billing.charge", {
    execute: (quote, ctx) => {
      if (!charged.has(ctx.intentId)) charged.set(ctx.intentId, { charge_id: "ch_1", ...quote });
      if (dropOnce) {
        dropOnce = false;
        return { outcome: "unknown" };
      }
      return { outcome: "applied", value: charged.get(ctx.intentId) };
    },
    reconcile: (_quote, ctx) =>
      charged.has(ctx.intentId)
        ? { resolution: "resolved_applied", value: charged.get(ctx.intentId) }
        : { resolution: "resolved_not_applied" },
  });

const result = await app.run(checkout, { item: "pro-plan" });
console.log("Completed:", result, "Total charges:", charged.size);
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

checkout = (
    define_flow("checkout")
    .call("step.quote", "pricing.quote", {"kind": "input"}, "quote")
    .effect(
        "step.charge",
        "billing.charge",
        EffectProfiles.on_commit(),
        {"kind": "binding", "name": "quote"},
        "primary",
    )
    .finish_binding("quote")
)

charged: dict[str, dict[str, object]] = {}
drop_once = True

app = LocalApp()

@app.component("pricing.quote")
def quote(order: dict[str, object]) -> dict[str, object]:
    return {**order, "total_cents": 4900}

def execute_charge(quote_val: dict[str, object], intent_id: str) -> dict[str, object]:
    global drop_once
    charged.setdefault(intent_id, {"charge_id": "ch_1", **quote_val})
    if drop_once:
        drop_once = False
        return {"outcome": "unknown"}
    return {"outcome": "applied", "value": charged[intent_id]}

def reconcile_charge(_quote_val: dict[str, object], intent_id: str) -> dict[str, object]:
    if intent_id in charged:
        return {"resolution": "resolved_applied", "value": charged[intent_id]}
    return {"resolution": "resolved_not_applied"}

app.effect("billing.charge", execute=execute_charge, reconcile=reconcile_charge)

result = app.run(checkout, {"item": "pro-plan"})
print("Completed:", result, "Total charges:", len(charged))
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

type Order struct {
	Item string `json:"item"`
}

type Quote struct {
	Item       string `json:"item"`
	TotalCents int    `json:"total_cents"`
}

func main() {
	if telic.MaybeServeLocalBridge() {
		return
	}
	flow, err := telic.NewSimpleFlow[Order, Quote]("checkout")
	if err != nil {
		log.Fatal(err)
	}
	quoteBinding := telic.SimpleCall[Order, Quote, Order, Quote](flow, "step.quote", "pricing.quote", telic.InputExpr(), "quote")
	candidate := flow.FinishBinding(quoteBinding)

	app := telic.NewLocalApp(telic.DiscoverCliEngine(""))
	telic.RegisterLocalComponent(app, "pricing.quote", func(in Order) (Quote, error) {
		return Quote{Item: in.Item, TotalCents: 4900}, nil
	})
	out, err := telic.RunLocal(app, candidate, Order{Item: "pro-plan"}, "run:starter")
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
struct Order {
    item: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Quote {
    item: String,
    total_cents: i64,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut flow = SimpleFlow::<Order, Quote>::new("checkout");
    let quote = flow.call::<Order, Quote>("step.quote", "pricing.quote", telic::Expression::Input, "quote");
    flow.effect::<Quote, Quote>("step.charge", "billing.charge", effect_on_commit(), quote.expr(), "primary");
    let candidate = flow.finish_binding(&quote);

    let app = LocalApp::new()
        .component::<Order, Quote, _>("pricing.quote", |order| {
            Ok(Quote { item: order.item, total_cents: 4900 })
        })
        .effect::<Quote, Quote, _, _>(
            "billing.charge",
            |q, _intent| Ok(SimpleEffectOutcome::Applied(q)),
            |q, _intent| Ok(SimpleReconcileOutcome::ResolvedApplied(q)),
        );

    let out = app.run(&candidate, &Order { item: "pro-plan".to_owned() }, "run:starter")?;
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

/// Run `telic inspect --store <sqlite|dir> --path <path> [--run <run-id>] [--domain <domain>] [--json]`.
pub fn run_inspect(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut store_kind: Option<String> = None;
    let mut store_path: Option<PathBuf> = None;
    let mut run_id: Option<String> = None;
    let mut domain: Option<String> = None;
    let mut as_json = false;
    let mut idx = 0_usize;

    while idx < args.len() {
        match args[idx].as_str() {
            "-h" | "--help" => {
                println!(
                    "usage: telic inspect --store <sqlite|dir> --path <path> [--run <run-id>] [--domain <domain>] [--json]"
                );
                return Ok(());
            }
            "--store" => {
                idx += 1;
                store_kind = Some(args.get(idx).ok_or("--store requires sqlite or dir")?.clone());
            }
            "--path" => {
                idx += 1;
                store_path = Some(PathBuf::from(
                    args.get(idx).ok_or("--path requires a store path")?,
                ));
            }
            "--run" => {
                idx += 1;
                run_id = Some(args.get(idx).ok_or("--run requires a run_id")?.clone());
            }
            "--domain" => {
                idx += 1;
                domain = Some(args.get(idx).ok_or("--domain requires a domain name")?.clone());
            }
            "--json" => as_json = true,
            other => {
                return Err(format!("unknown option {other:?} for inspect").into());
            }
        }
        idx += 1;
    }

    let kind = store_kind
        .as_deref()
        .ok_or("inspect requires --store <sqlite|dir>")?;
    let path = store_path
        .as_deref()
        .ok_or("inspect requires --path <store-path>")?;
    if !Path::new(path).exists() {
        return Err(format!("store path does not exist: {}", path.display()).into());
    }

    match kind {
        "sqlite" => {
            if let Some(explicit_domain) = domain.as_deref() {
                let store = SqliteStore::open_read_only(path, explicit_domain)?;
                let mut control = DurableStoreControl::open(store)?;
                inspect_control(&mut control, run_id.as_deref(), as_json)
            } else {
                let default_store = SqliteStore::open_read_only(path, "default")?;
                let mut default_control = DurableStoreControl::open(default_store)?;
                match inspect_control(&mut default_control, run_id.as_deref(), as_json) {
                    Ok(()) => Ok(()),
                    Err(err) if err.to_string().contains("durable state is not initialized") => {
                        let manifest_store = SqliteStore::open_read_only(path, "manifest-apply")?;
                        let mut manifest_control = DurableStoreControl::open(manifest_store)?;
                        inspect_control(&mut manifest_control, run_id.as_deref(), as_json)
                    }
                    Err(err) => Err(err),
                }
            }
        }
        "dir" | "directory" => {
            let store = DirectoryStore::open_read_only(path)?;
            let mut control = DurableStoreControl::open(store)?;
            inspect_control(&mut control, run_id.as_deref(), as_json)
        }
        other => Err(format!("unsupported --store {other:?}; expected sqlite or dir").into()),
    }
}

#[allow(clippy::too_many_lines)]
fn inspect_control<S: telic_durable::DurableStore>(
    control: &mut DurableStoreControl<S>,
    run_id: Option<&str>,
    as_json: bool,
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

        if as_json {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "observed_revision": observed_revision,
                    "run": current,
                    "occurrences": occurrences,
                    "effects": effects,
                    "waits": waits
                }))?
            );
        } else {
            println!("Run: {}", current.run_id);
            println!("  Plan ID:       {}", current.plan_id);
            println!("  Execution:     {:?}", current.execution_status);
            println!("  Continuation:  {:?}", current.continuation_status);
            println!("  Settlement:    {:?}", current.world_settlement);
            println!(
                "  Epoch / Fence: {} / {}",
                current.epoch, current.execution_fence
            );
            println!("  Occurrences ({}):", occurrences.len());
            for occ in &occurrences {
                println!(
                    "    - {}  state={:?}  outcome={:?}",
                    short_id(&occ.occurrence_id),
                    occ.state,
                    occ.outcome
                );
            }
            println!("  Effects ({}):", effects.len());
            for eff in &effects {
                println!(
                    "    - {}  state={:?}  reconciliation={:?}",
                    short_id(&eff.intent_id),
                    eff.state,
                    eff.reconciliation
                );
            }
            println!("  Waits ({}):", waits.len());
            for wait in &waits {
                println!("    - {}  state={:?}", short_id(&wait.wait_id), wait.state);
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
        println!("No runs found in store (revision {}).", page.observed_revision);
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
