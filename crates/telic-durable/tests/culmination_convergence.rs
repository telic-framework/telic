//! End-to-end durable Culmination & Convergence adversarial tests.

/// Shared test support utilities.
pub mod support;

use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use serde_json::{Value, json};
use telic_core::{
    ComponentContract, ConvergenceSpec, Definition, DispatchPolicy, EffectContract, EffectProfile,
    Expression, IR_VERSION, MutationKind, Operation, PlanCandidate, ReconciliationMode, Region,
    RunFailureClass, ScopeCriterion, Step, WorldOutcome, content_id, seal_plan,
};
use telic_durable::{
    DURABLE_CONTROL_VERSION, DurableBoundary, DurableCommand, DurableResponse, MemoryStore,
};
use telic_runtime::{
    AdmittedPluginRouter, CompositionError, ExecutionBinding, ExecutionOperationKind, PluginEffect,
    PluginHost, PluginManifest, PluginOperation, PluginRequest, PluginResponse,
    RUNTIME_COMPOSITION_VERSION, RuntimeCompositionGraph, RuntimeImplementation,
    RuntimeProviderDescriptor, RuntimeResult,
};

use support::{execution, open_control};

#[derive(Clone)]
struct AgentPlugin {
    body_calls: Arc<AtomicUsize>,
    publish_calls: Arc<AtomicUsize>,
    always_violate: bool,
}

#[derive(Clone)]
struct OraclePlugin {
    verify_calls: Arc<AtomicUsize>,
    inconclusive_once: bool,
}

#[derive(Clone)]
struct ConvergenceHarness {
    body_calls: Arc<AtomicUsize>,
    verify_calls: Arc<AtomicUsize>,
    publish_calls: Arc<AtomicUsize>,
    inconclusive_once: bool,
    always_violate: bool,
}

impl ConvergenceHarness {
    fn new(inconclusive_once: bool, always_violate: bool) -> Self {
        Self {
            body_calls: Arc::new(AtomicUsize::new(0)),
            verify_calls: Arc::new(AtomicUsize::new(0)),
            publish_calls: Arc::new(AtomicUsize::new(0)),
            inconclusive_once,
            always_violate,
        }
    }

    fn router(&self) -> AdmittedPluginRouter {
        let mut providers: BTreeMap<String, Box<dyn PluginHost>> = BTreeMap::new();
        providers.insert(
            "provider:agent".to_owned(),
            Box::new(AgentPlugin {
                body_calls: Arc::clone(&self.body_calls),
                publish_calls: Arc::clone(&self.publish_calls),
                always_violate: self.always_violate,
            }),
        );
        providers.insert(
            "provider:oracle".to_owned(),
            Box::new(OraclePlugin {
                verify_calls: Arc::clone(&self.verify_calls),
                inconclusive_once: self.inconclusive_once,
            }),
        );
        AdmittedPluginRouter::new(independent_binding(false), providers).expect("router builds")
    }
}

impl PluginHost for AgentPlugin {
    fn invoke(&mut self, request: PluginRequest) -> RuntimeResult<PluginResponse> {
        match request {
            PluginRequest::Describe => Ok(PluginResponse::Manifest {
                manifest: PluginManifest {
                    plugin_version: telic_runtime::PLUGIN_VERSION.to_owned(),
                    implementation_id: "impl:agent".to_owned(),
                    components: BTreeMap::from([(
                        "agent.propose".to_owned(),
                        PluginOperation {
                            implementation_revision: "1".to_owned(),
                        },
                    )]),
                    effects: BTreeMap::from([(
                        "repo.publish".to_owned(),
                        PluginEffect {
                            implementation_revision: "1".to_owned(),
                            can_reconcile: true,
                        },
                    )]),
                },
            }),
            PluginRequest::Call { component, input } => {
                assert_eq!(component, "agent.propose");
                let count = self.body_calls.fetch_add(1, Ordering::SeqCst) + 1;
                let prior_count = input
                    .get("ctx")
                    .and_then(|c| c.get("prior_verdicts"))
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                let attempt = input
                    .get("ctx")
                    .and_then(|c| c.get("attempt"))
                    .and_then(Value::as_u64)
                    .unwrap_or(1);
                let fixed = prior_count > 0 && !self.always_violate;
                Ok(PluginResponse::CallResult {
                    value: json!({
                        "patch": if fixed { "safe-fix" } else { "buggy-draft" },
                        "attempt": attempt,
                        "body_call": count,
                        "saw_prior_verdicts": prior_count,
                    }),
                })
            }
            PluginRequest::PrepareEffect { operation, .. } => {
                assert_eq!(operation, "repo.publish");
                Ok(PluginResponse::Prepared)
            }
            PluginRequest::DispatchEffect {
                operation, attempt, ..
            } => {
                assert_eq!(operation, "repo.publish");
                self.publish_calls.fetch_add(1, Ordering::SeqCst);
                Ok(PluginResponse::EffectResult {
                    attempt,
                    outcome: WorldOutcome::Applied,
                    value: Some(json!({"published": true})),
                })
            }
            other @ PluginRequest::ReconcileEffect { .. } => {
                panic!("unexpected agent plugin request {other:?}")
            }
        }
    }
}

impl PluginHost for OraclePlugin {
    fn invoke(&mut self, request: PluginRequest) -> RuntimeResult<PluginResponse> {
        match request {
            PluginRequest::Describe => Ok(PluginResponse::Manifest {
                manifest: PluginManifest {
                    plugin_version: telic_runtime::PLUGIN_VERSION.to_owned(),
                    implementation_id: "impl:oracle".to_owned(),
                    components: BTreeMap::from([(
                        "oracle.verify".to_owned(),
                        PluginOperation {
                            implementation_revision: "1".to_owned(),
                        },
                    )]),
                    effects: BTreeMap::new(),
                },
            }),
            PluginRequest::Call { component, input } => {
                assert_eq!(component, "oracle.verify");
                let vcount = self.verify_calls.fetch_add(1, Ordering::SeqCst) + 1;
                if self.inconclusive_once && vcount == 1 {
                    return Ok(PluginResponse::CallResult {
                        value: json!({
                            "status": "inconclusive",
                            "code": "oracle_timeout",
                            "reason": "transient oracle unavailable"
                        }),
                    });
                }
                let patch = input
                    .get("candidate")
                    .and_then(|c| c.get("patch"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if patch == "safe-fix" {
                    Ok(PluginResponse::CallResult {
                        value: json!({
                            "status": "satisfied",
                            "evidence": {"verified_patch": patch}
                        }),
                    })
                } else {
                    Ok(PluginResponse::CallResult {
                        value: json!({
                            "status": "violated",
                            "fingerprint": {
                                "law": "no-buggy-patch",
                                "checkpoint": "static-check",
                                "code": "buggy_draft"
                            },
                            "counterexample": {"patch": patch},
                            "diagnostics": "candidate patch is buggy"
                        }),
                    })
                }
            }
            other => panic!("unexpected oracle plugin request {other:?}"),
        }
    }
}

fn independent_binding(share_impl: bool) -> ExecutionBinding {
    let agent_manifest = PluginManifest {
        plugin_version: telic_runtime::PLUGIN_VERSION.to_owned(),
        implementation_id: "impl:agent".to_owned(),
        components: BTreeMap::from([(
            "agent.propose".to_owned(),
            PluginOperation {
                implementation_revision: "1".to_owned(),
            },
        )]),
        effects: BTreeMap::from([(
            "repo.publish".to_owned(),
            PluginEffect {
                implementation_revision: "1".to_owned(),
                can_reconcile: true,
            },
        )]),
    };
    let oracle_impl_id = if share_impl {
        "impl:agent"
    } else {
        "impl:oracle"
    };
    let oracle_manifest = PluginManifest {
        plugin_version: telic_runtime::PLUGIN_VERSION.to_owned(),
        implementation_id: oracle_impl_id.to_owned(),
        components: BTreeMap::from([(
            "oracle.verify".to_owned(),
            PluginOperation {
                implementation_revision: "1".to_owned(),
            },
        )]),
        effects: BTreeMap::new(),
    };
    let agent_cfg = content_id("test.cfg/1", &"agent").unwrap();
    let oracle_cfg = content_id("test.cfg/1", &"oracle").unwrap();
    let agent_provider = RuntimeProviderDescriptor {
        version: RUNTIME_COMPOSITION_VERSION.to_owned(),
        provider_id: "provider:agent".to_owned(),
        implementation: RuntimeImplementation {
            implementation_id: "impl:agent".to_owned(),
            revision: "1".to_owned(),
        },
        provides: vec![
            ExecutionOperationKind::Component.service_key("agent.propose"),
            ExecutionOperationKind::Effect.service_key("repo.publish"),
        ],
        requires: Vec::new(),
        properties: BTreeMap::new(),
        configuration_schema_digest: agent_cfg.clone(),
        configuration_fingerprint: agent_cfg,
    };
    let oracle_provider = RuntimeProviderDescriptor {
        version: RUNTIME_COMPOSITION_VERSION.to_owned(),
        provider_id: "provider:oracle".to_owned(),
        implementation: RuntimeImplementation {
            implementation_id: oracle_impl_id.to_owned(),
            revision: "1".to_owned(),
        },
        provides: vec![ExecutionOperationKind::Component.service_key("oracle.verify")],
        requires: Vec::new(),
        properties: BTreeMap::new(),
        configuration_schema_digest: oracle_cfg.clone(),
        configuration_fingerprint: oracle_cfg,
    };
    let graph = RuntimeCompositionGraph::build(vec![agent_provider, oracle_provider]).unwrap();
    ExecutionBinding::admit(
        &graph,
        &BTreeMap::from([
            ("provider:agent".to_owned(), agent_manifest),
            ("provider:oracle".to_owned(), oracle_manifest),
        ]),
    )
    .unwrap()
}

fn convergence_candidate(max_attempts: u32) -> PlanCandidate {
    PlanCandidate {
        ir_version: IR_VERSION.to_owned(),
        name: "verifiable-agent".to_owned(),
        entry: "main".to_owned(),
        components: vec![
            ComponentContract {
                id: "agent.propose".to_owned(),
                input_schema: Value::Bool(true),
                output_schema: Value::Bool(true),
                output_artifact_kind: "telic.test-candidate/1".to_owned(),
                requirements: BTreeMap::new(),
            },
            ComponentContract {
                id: "oracle.verify".to_owned(),
                input_schema: Value::Bool(true),
                output_schema: Value::Bool(true),
                output_artifact_kind: "telic.test-verdict/1".to_owned(),
                requirements: BTreeMap::new(),
            },
        ],
        effects: vec![EffectContract {
            id: "repo.publish".to_owned(),
            input_schema: Value::Bool(true),
            output_schema: Value::Bool(true),
            profile: EffectProfile {
                mutation: MutationKind::Mutating,
                dispatch: DispatchPolicy::OnScopeCommit,
                reconciliation: ReconciliationMode::Queryable,
                keyed_idempotency: true,
                irreversible: false,
            },
            requirements: BTreeMap::new(),
        }],
        definitions: vec![
            Definition {
                id: "main".to_owned(),
                input_schema: Value::Bool(true),
                output_schema: Value::Bool(true),
                body: Region {
                    steps: vec![Step {
                        id: "converge".to_owned(),
                        operation: Operation::Scope {
                            body: Box::new(Region {
                                steps: vec![
                                    Step {
                                        id: "propose".to_owned(),
                                        operation: Operation::Call {
                                            component: "agent.propose".to_owned(),
                                            input: Expression::Object {
                                                fields: BTreeMap::from([
                                                    ("task".to_owned(), Expression::Input),
                                                    (
                                                        "ctx".to_owned(),
                                                        Expression::Binding {
                                                            name: "attempt_ctx".to_owned(),
                                                        },
                                                    ),
                                                ]),
                                            },
                                            bind: Some("draft".to_owned()),
                                        },
                                    },
                                    Step {
                                        id: "stage_publish".to_owned(),
                                        operation: Operation::Effect {
                                            effect: "repo.publish".to_owned(),
                                            input: Expression::Binding {
                                                name: "draft".to_owned(),
                                            },
                                            occurrence: "1".to_owned(),
                                            bind: None,
                                        },
                                    },
                                ],
                                result: Expression::Binding {
                                    name: "draft".to_owned(),
                                },
                            }),
                            convergence: Some(ConvergenceSpec {
                                max_attempts,
                                context_bind: Some("attempt_ctx".to_owned()),
                            }),
                            criterion: Some(ScopeCriterion {
                                definition: "verify_patch".to_owned(),
                                independent_binding: true,
                            }),
                            bind: Some("verified".to_owned()),
                        },
                    }],
                    result: Expression::Binding {
                        name: "verified".to_owned(),
                    },
                },
            },
            Definition {
                id: "verify_patch".to_owned(),
                input_schema: Value::Bool(true),
                output_schema: Value::Bool(true),
                body: Region {
                    steps: vec![Step {
                        id: "run_oracle".to_owned(),
                        operation: Operation::Call {
                            component: "oracle.verify".to_owned(),
                            input: Expression::Input,
                            bind: Some("verdict".to_owned()),
                        },
                    }],
                    result: Expression::Binding {
                        name: "verdict".to_owned(),
                    },
                },
            },
        ],
        metadata: BTreeMap::new(),
    }
}

#[test]
fn independent_binding_rejects_alias_spoofed_same_implementation_id() {
    let plan = seal_plan(convergence_candidate(2)).expect("plan seals");
    let spoofed = independent_binding(true);
    let err = spoofed
        .admit_plan(&plan)
        .expect_err("shared implementation_id must fail independent_binding");
    assert!(matches!(
        err,
        CompositionError::InvalidExecutionBinding { .. }
    ));
    let honest = independent_binding(false);
    honest.admit_plan(&plan).expect("disjoint bindings admit");
}

#[test]
fn durable_convergence_aborts_attempt_1_and_commits_attempt_2_once() {
    let run_id = "run:converge-2";
    let plugin = ConvergenceHarness::new(false, false);
    let mut control = open_control(
        MemoryStore::new(),
        plugin.router(),
        independent_binding(false),
    )
    .expect("runtime opens");
    let response = control
        .submit(DurableCommand::StartRun {
            control_version: DURABLE_CONTROL_VERSION.to_owned(),
            run_id: run_id.to_owned(),
            candidate: convergence_candidate(3),
            input: json!({"goal": "fix bug"}),
            execution: execution(run_id),
        })
        .expect("run converges");
    let value = support::expect_completed_value(response);
    assert_eq!(value["patch"], "safe-fix");
    assert_eq!(value["attempt"], 2);
    assert_eq!(value["saw_prior_verdicts"], 1);
    assert_eq!(plugin.body_calls.load(Ordering::SeqCst), 2);
    assert_eq!(plugin.verify_calls.load(Ordering::SeqCst), 2);
    // Crucial safety invariant: Attempt 1's staged mutation was aborted; only Attempt 2 dispatched!
    assert_eq!(plugin.publish_calls.load(Ordering::SeqCst), 1);
}

#[test]
fn durable_inconclusive_criterion_resumes_without_rerunning_scope_body() {
    let run_id = "run:inconclusive-resume";
    let plugin = ConvergenceHarness::new(true, false);
    let mut first = open_control(
        MemoryStore::new(),
        plugin.router(),
        independent_binding(false),
    )
    .expect("runtime opens");
    let DurableResponse::RunBoundary {
        boundary:
            DurableBoundary::CulminationInconclusive {
                scope_attempt,
                code,
                ..
            },
    } = first
        .submit(DurableCommand::StartRun {
            control_version: DURABLE_CONTROL_VERSION.to_owned(),
            run_id: run_id.to_owned(),
            candidate: convergence_candidate(2),
            input: json!({"goal": "inconclusive test"}),
            execution: execution(run_id),
        })
        .expect("inconclusive boundary")
    else {
        panic!("expected CulminationInconclusive boundary");
    };
    assert_eq!(scope_attempt, 1);
    assert_eq!(code, "oracle_timeout");
    assert_eq!(plugin.body_calls.load(Ordering::SeqCst), 1);
    assert_eq!(plugin.verify_calls.load(Ordering::SeqCst), 1);
    assert_eq!(plugin.publish_calls.load(Ordering::SeqCst), 0);

    // Reopen store after simulated crash/restart and resume:
    // Attempt 1's criterion re-runs (without re-running Scope.body!), returns Violated,
    // then Attempt 2 runs body + criterion -> Satisfied -> commits once!
    let (store, _) = first.into_parts();
    let mut resumed =
        open_control(store, plugin.router(), independent_binding(false)).expect("reopens");
    let value = support::expect_completed_value(
        resumed
            .submit(DurableCommand::ResumeRun {
                control_version: DURABLE_CONTROL_VERSION.to_owned(),
                run_id: run_id.to_owned(),
                execution: execution(run_id),
            })
            .expect("resumes to completion"),
    );
    assert_eq!(value["patch"], "safe-fix");
    assert_eq!(value["attempt"], 2);
    // Scope.body ran ONCE for attempt 1 and ONCE for attempt 2 (total 2, NOT 3!).
    assert_eq!(plugin.body_calls.load(Ordering::SeqCst), 2);
    // Criterion ran 3 times: attempt 1 Inconclusive -> attempt 1 Violated -> attempt 2 Satisfied!
    assert_eq!(plugin.verify_calls.load(Ordering::SeqCst), 3);
    assert_eq!(plugin.publish_calls.load(Ordering::SeqCst), 1);
}

#[test]
fn durable_exhausted_convergence_fails_unconverged_with_zero_writes() {
    let run_id = "run:unconverged";
    let plugin = ConvergenceHarness::new(false, true);
    let mut control = open_control(
        MemoryStore::new(),
        plugin.router(),
        independent_binding(false),
    )
    .expect("runtime opens");
    let DurableResponse::RunBoundary {
        boundary: DurableBoundary::Failed { failure },
    } = control
        .submit(DurableCommand::StartRun {
            control_version: DURABLE_CONTROL_VERSION.to_owned(),
            run_id: run_id.to_owned(),
            candidate: convergence_candidate(2),
            input: json!({"goal": "impossible"}),
            execution: execution(run_id),
        })
        .expect("run fails unconverged")
    else {
        panic!("expected Failed boundary");
    };
    assert_eq!(failure.class, RunFailureClass::CulminationUnconverged);
    assert_eq!(failure.code, "culmination_unconverged");
    assert_eq!(plugin.body_calls.load(Ordering::SeqCst), 2);
    assert_eq!(plugin.verify_calls.load(Ordering::SeqCst), 2);
    assert_eq!(plugin.publish_calls.load(Ordering::SeqCst), 0);
}
