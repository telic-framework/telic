//! Kernel-level Culmination & Convergence static and admission invariant tests.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use telic_core::{
    COMMAND_VERSION, CRITERION_VERDICT_ARTIFACT_KIND, CULMINATION_WITNESS_ARTIFACT_KIND, Command,
    CommandEnvelope, CommandReceiptStatus, ComponentContract, ConvergenceSpec, CoreError,
    CriterionVerdict, CulminationWitness, Definition, DispatchPolicy, EFFECT_ARGS_ARTIFACT_KIND,
    EFFECT_SCHEMA_VERSION, EffectContract, EffectIntentIdentityInput, EffectProfile, Expression,
    IR_VERSION, InitialAttemptSpec, Machine, MutationKind, Operation, PlanCandidate, ROOT_SCOPE_ID,
    RUN_INPUT_ARTIFACT_KIND, ReconciliationMode, Region, SCOPE_CANDIDATE_ARTIFACT_KIND,
    ScopeCriterion, ScopeStatus, Step, VerdictFingerprint, canonical_bytes, content_id,
    effect_intent_id, plan_invocation_id, plan_scope_id_for_attempt, seal_plan,
};

fn component(id: &str) -> ComponentContract {
    ComponentContract {
        id: id.to_owned(),
        input_schema: Value::Bool(true),
        output_schema: Value::Bool(true),
        output_artifact_kind: "telic.test-output/1".to_owned(),
        requirements: BTreeMap::new(),
    }
}

fn mutating_effect(id: &str, dispatch: DispatchPolicy) -> EffectContract {
    EffectContract {
        id: id.to_owned(),
        input_schema: Value::Bool(true),
        output_schema: Value::Bool(true),
        profile: EffectProfile {
            mutation: MutationKind::Mutating,
            dispatch,
            reconciliation: ReconciliationMode::Queryable,
            keyed_idempotency: true,
            irreversible: false,
        },
        requirements: BTreeMap::new(),
    }
}

fn base_candidate(definitions: Vec<Definition>) -> PlanCandidate {
    PlanCandidate {
        ir_version: IR_VERSION.to_owned(),
        name: "culmination-test".to_owned(),
        entry: "main".to_owned(),
        components: vec![component("propose"), component("verify")],
        effects: vec![mutating_effect("publish", DispatchPolicy::OnScopeCommit)],
        definitions,
        metadata: BTreeMap::new(),
    }
}

fn def(id: &str, body: Region) -> Definition {
    Definition {
        id: id.to_owned(),
        input_schema: Value::Bool(true),
        output_schema: Value::Bool(true),
        body,
    }
}

#[test]
fn static_validation_rejects_invalid_convergence_and_criterion_shapes() {
    // 1. convergence without criterion
    let plan = base_candidate(vec![def(
        "main",
        Region {
            steps: vec![Step {
                id: "s1".to_owned(),
                operation: Operation::Scope {
                    body: Box::new(Region {
                        steps: vec![],
                        result: Expression::Literal { value: json!(1) },
                    }),
                    convergence: Some(ConvergenceSpec {
                        max_attempts: 2,
                        context_bind: None,
                    }),
                    criterion: None,
                    bind: None,
                },
            }],
            result: Expression::Literal { value: Value::Null },
        },
    )]);
    assert!(matches!(seal_plan(plan), Err(CoreError::Validation(_))));

    // 2. max_attempts == 0 and max_attempts == 33
    for invalid in [0u32, 33u32] {
        let plan = base_candidate(vec![
            def(
                "main",
                Region {
                    steps: vec![Step {
                        id: "s1".to_owned(),
                        operation: Operation::Scope {
                            body: Box::new(Region {
                                steps: vec![],
                                result: Expression::Literal { value: json!(1) },
                            }),
                            convergence: Some(ConvergenceSpec {
                                max_attempts: invalid,
                                context_bind: None,
                            }),
                            criterion: Some(ScopeCriterion {
                                definition: "check".to_owned(),
                                independent_binding: false,
                            }),
                            bind: None,
                        },
                    }],
                    result: Expression::Literal { value: Value::Null },
                },
            ),
            def(
                "check",
                Region {
                    steps: vec![],
                    result: Expression::Literal {
                        value: json!({"status": "satisfied"}),
                    },
                },
            ),
        ]);
        assert!(matches!(seal_plan(plan), Err(CoreError::Validation(_))));
    }

    // 3. criterion transitively mutating
    let mutating_crit = base_candidate(vec![
        def(
            "main",
            Region {
                steps: vec![Step {
                    id: "s1".to_owned(),
                    operation: Operation::Scope {
                        body: Box::new(Region {
                            steps: vec![],
                            result: Expression::Literal { value: json!(1) },
                        }),
                        convergence: None,
                        criterion: Some(ScopeCriterion {
                            definition: "check".to_owned(),
                            independent_binding: false,
                        }),
                        bind: None,
                    },
                }],
                result: Expression::Literal { value: Value::Null },
            },
        ),
        def(
            "check",
            Region {
                steps: vec![Step {
                    id: "e1".to_owned(),
                    operation: Operation::Effect {
                        effect: "publish".to_owned(),
                        input: Expression::Literal { value: json!({}) },
                        occurrence: "1".to_owned(),
                        bind: None,
                    },
                }],
                result: Expression::Literal {
                    value: json!({"status": "satisfied"}),
                },
            },
        ),
    ]);
    assert!(matches!(
        seal_plan(mutating_crit),
        Err(CoreError::Validation(_))
    ));

    // 4. nested child scope inside criterion-guarded scope with on_scope_commit mutating effect
    let nested_bypass = base_candidate(vec![
        def(
            "main",
            Region {
                steps: vec![Step {
                    id: "outer".to_owned(),
                    operation: Operation::Scope {
                        body: Box::new(Region {
                            steps: vec![Step {
                                id: "inner".to_owned(),
                                operation: Operation::Scope {
                                    body: Box::new(Region {
                                        steps: vec![Step {
                                            id: "e1".to_owned(),
                                            operation: Operation::Effect {
                                                effect: "publish".to_owned(),
                                                input: Expression::Literal { value: json!({}) },
                                                occurrence: "1".to_owned(),
                                                bind: None,
                                            },
                                        }],
                                        result: Expression::Literal { value: Value::Null },
                                    }),
                                    convergence: None,
                                    criterion: None,
                                    bind: None,
                                },
                            }],
                            result: Expression::Literal { value: json!(1) },
                        }),
                        convergence: None,
                        criterion: Some(ScopeCriterion {
                            definition: "check".to_owned(),
                            independent_binding: false,
                        }),
                        bind: None,
                    },
                }],
                result: Expression::Literal { value: Value::Null },
            },
        ),
        def(
            "check",
            Region {
                steps: vec![],
                result: Expression::Literal {
                    value: json!({"status": "satisfied"}),
                },
            },
        ),
    ]);
    assert!(matches!(
        seal_plan(nested_bypass),
        Err(CoreError::Validation(_))
    ));

    // 5. independent_binding with overlapping component
    let shared_op = base_candidate(vec![
        def(
            "main",
            Region {
                steps: vec![Step {
                    id: "s1".to_owned(),
                    operation: Operation::Scope {
                        body: Box::new(Region {
                            steps: vec![Step {
                                id: "c1".to_owned(),
                                operation: Operation::Call {
                                    component: "propose".to_owned(),
                                    input: Expression::Literal { value: json!({}) },
                                    bind: Some("x".to_owned()),
                                },
                            }],
                            result: Expression::Binding {
                                name: "x".to_owned(),
                            },
                        }),
                        convergence: None,
                        criterion: Some(ScopeCriterion {
                            definition: "check".to_owned(),
                            independent_binding: true,
                        }),
                        bind: None,
                    },
                }],
                result: Expression::Literal { value: Value::Null },
            },
        ),
        def(
            "check",
            Region {
                steps: vec![Step {
                    id: "c2".to_owned(),
                    operation: Operation::Call {
                        component: "propose".to_owned(),
                        input: Expression::Literal { value: json!({}) },
                        bind: Some("v".to_owned()),
                    },
                }],
                result: Expression::Binding {
                    name: "v".to_owned(),
                },
            },
        ),
    ]);
    assert!(matches!(
        seal_plan(shared_op),
        Err(CoreError::Validation(_))
    ));
}

#[test]
fn machine_enforces_witness_admission_and_monotonic_attempt_retries() {
    let plan = seal_plan(base_candidate(vec![
        def(
            "main",
            Region {
                steps: vec![Step {
                    id: "converge".to_owned(),
                    operation: Operation::Scope {
                        body: Box::new(Region {
                            steps: vec![Step {
                                id: "e1".to_owned(),
                                operation: Operation::Effect {
                                    effect: "publish".to_owned(),
                                    input: Expression::Literal { value: json!({}) },
                                    occurrence: "1".to_owned(),
                                    bind: None,
                                },
                            }],
                            result: Expression::Literal {
                                value: json!({"ok": true}),
                            },
                        }),
                        convergence: Some(ConvergenceSpec {
                            max_attempts: 2,
                            context_bind: Some("ctx".to_owned()),
                        }),
                        criterion: Some(ScopeCriterion {
                            definition: "check".to_owned(),
                            independent_binding: true,
                        }),
                        bind: Some("res".to_owned()),
                    },
                }],
                result: Expression::Binding {
                    name: "res".to_owned(),
                },
            },
        ),
        def(
            "check",
            Region {
                steps: vec![Step {
                    id: "v1".to_owned(),
                    operation: Operation::Call {
                        component: "verify".to_owned(),
                        input: Expression::Input,
                        bind: Some("v".to_owned()),
                    },
                }],
                result: Expression::Binding {
                    name: "v".to_owned(),
                },
            },
        ),
    ]))
    .expect("valid plan seals");

    let mut machine = Machine::new();
    machine.insert_plan(plan.clone()).unwrap();
    let binding_ref = machine
        .put_artifact(
            telic_core::EXECUTION_BINDING_ARTIFACT_KIND,
            canonical_bytes(&json!({"binding": true})).unwrap(),
        )
        .unwrap();
    let input_ref = machine
        .put_artifact(
            RUN_INPUT_ARTIFACT_KIND,
            canonical_bytes(&json!({})).unwrap(),
        )
        .unwrap();
    let run_id = "run:culmination-machine";
    let start_cmd_id = content_id(COMMAND_VERSION, &("start", run_id)).unwrap();
    let material = telic_core::durable_internal::MachineStartRunMaterial::new(
        start_cmd_id.clone(),
        plan.clone(),
        machine.artifact(&binding_ref).unwrap().clone(),
        machine.artifact(&input_ref).unwrap().clone(),
    )
    .unwrap();
    let receipt = machine
        .submit(CommandEnvelope {
            command_version: COMMAND_VERSION.to_owned(),
            command_id: start_cmd_id,
            actor: "actor:test".to_owned(),
            run_id: run_id.to_owned(),
            expected_precondition: None,
            command: Command::StartRun {
                plan_id: plan.plan_id.clone(),
                binding_context: binding_ref.artifact_id.clone(),
                input: input_ref,
                material_digest: material.material_digest().to_owned(),
                initial_attempt: InitialAttemptSpec {
                    attempt_id: content_id("telic.test-attempt/1", &(run_id, 1)).unwrap(),
                    continuation_id: content_id("telic.test-cont/1", &(run_id, 1)).unwrap(),
                    occurrence_binding: binding_ref.artifact_id.clone(),
                    continuation_epoch: 0,
                    execution_fence: 1,
                },
            },
        })
        .unwrap();
    assert_eq!(receipt.status, CommandReceiptStatus::Applied);

    let root_inv = plan_invocation_id(run_id, &plan.plan_id, "main", &[]).unwrap();
    let scope_1 =
        plan_scope_id_for_attempt(run_id, &plan.plan_id, &root_inv, "main", &[0], 1).unwrap();
    let scope_2 =
        plan_scope_id_for_attempt(run_id, &plan.plan_id, &root_inv, "main", &[0], 2).unwrap();

    let submit = |machine: &mut Machine, tag: &str, command: Command| {
        let pre = machine.projection().runs[run_id].precondition_token();
        machine.submit(CommandEnvelope {
            command_version: COMMAND_VERSION.to_owned(),
            command_id: content_id(COMMAND_VERSION, &(run_id, tag)).unwrap(),
            actor: "actor:test".to_owned(),
            run_id: run_id.to_owned(),
            expected_precondition: Some(pre),
            command,
        })
    };

    // Cannot open attempt 2 before attempt 1 exists & aborts
    assert!(
        submit(
            &mut machine,
            "open-2-early",
            Command::OpenScope {
                scope_id: scope_2.clone(),
                parent_scope: ROOT_SCOPE_ID.to_owned(),
                invocation_id: root_inv.clone(),
                invocation_path: vec![],
                definition_id: "main".to_owned(),
                region_path: vec![],
                site_id: "converge".to_owned(),
                scope_attempt: 2,
                requires_witness: true,
            }
        )
        .is_err()
    );

    // Open attempt 1
    assert_eq!(
        submit(
            &mut machine,
            "open-1",
            Command::OpenScope {
                scope_id: scope_1.clone(),
                parent_scope: ROOT_SCOPE_ID.to_owned(),
                invocation_id: root_inv.clone(),
                invocation_path: vec![],
                definition_id: "main".to_owned(),
                region_path: vec![],
                site_id: "converge".to_owned(),
                scope_attempt: 1,
                requires_witness: true,
            }
        )
        .unwrap()
        .status,
        CommandReceiptStatus::Applied
    );

    // Propose mutating effect inside attempt 1
    let args_ref = machine
        .put_artifact(
            EFFECT_ARGS_ARTIFACT_KIND,
            canonical_bytes(&json!({})).unwrap(),
        )
        .unwrap();
    let intent_1 = effect_intent_id(&EffectIntentIdentityInput {
        run_id,
        plan_id: &plan.plan_id,
        invocation_id: &root_inv,
        site_id: "e1",
        scope_id: &scope_1,
        occurrence: "1",
        args: &args_ref,
        effect_schema_version: EFFECT_SCHEMA_VERSION,
    })
    .unwrap();
    assert_eq!(
        submit(
            &mut machine,
            "propose-1",
            Command::ProposeEffect {
                scope_id: scope_1.clone(),
                invocation_id: root_inv.clone(),
                invocation_path: vec![],
                definition_id: "main".to_owned(),
                region_path: vec![0],
                site_id: "e1".to_owned(),
                occurrence: "1".to_owned(),
                operation: "publish".to_owned(),
                args: args_ref.clone(),
                execution_binding: binding_ref.clone(),
                occurrence_binding: content_id("telic.test-occ/1", &(run_id, 1)).unwrap(),
            }
        )
        .unwrap()
        .status,
        CommandReceiptStatus::Applied
    );
    assert!(
        machine.projection().runs[run_id]
            .effects
            .contains_key(&intent_1)
    );

    // Witnessless CommitScope on criterion-guarded scope MUST fail!
    assert!(
        submit(
            &mut machine,
            "commit-no-witness",
            Command::CommitScope {
                scope_id: scope_1.clone(),
                witness: None,
            }
        )
        .is_err()
    );

    // Witness pointing to a Violated verdict MUST fail!
    let cand_ref = machine
        .put_artifact(
            SCOPE_CANDIDATE_ARTIFACT_KIND,
            canonical_bytes(&json!({"ok": false})).unwrap(),
        )
        .unwrap();
    let violated_ref = machine
        .put_artifact(
            CRITERION_VERDICT_ARTIFACT_KIND,
            canonical_bytes(&CriterionVerdict::Violated {
                fingerprint: VerdictFingerprint {
                    law: "inv-1".to_owned(),
                    checkpoint: "step-1".to_owned(),
                    code: "bad_patch".to_owned(),
                },
                counterexample: json!({"line": 42}),
                diagnostics: Some("failed invariant".to_owned()),
            })
            .unwrap(),
        )
        .unwrap();
    let bad_witness_ref = machine
        .put_artifact(
            CULMINATION_WITNESS_ARTIFACT_KIND,
            canonical_bytes(&CulminationWitness {
                witness_version: CULMINATION_WITNESS_ARTIFACT_KIND.to_owned(),
                run_id: run_id.to_owned(),
                plan_id: plan.plan_id.clone(),
                scope_id: scope_1.clone(),
                scope_attempt: 1,
                candidate: cand_ref.clone(),
                verdict: violated_ref,
                verdict_value: CriterionVerdict::Violated {
                    fingerprint: VerdictFingerprint {
                        law: "inv-1".to_owned(),
                        checkpoint: "step-1".to_owned(),
                        code: "bad_patch".to_owned(),
                    },
                    counterexample: json!({"line": 42}),
                    diagnostics: Some("failed invariant".to_owned()),
                },
                independent_binding: true,
                body_providers: BTreeSet::from(["p-agent".to_owned()]),
                criterion_providers: BTreeSet::from(["p-oracle".to_owned()]),
            })
            .unwrap(),
        )
        .unwrap();
    assert!(
        submit(
            &mut machine,
            "commit-violated-witness",
            Command::CommitScope {
                scope_id: scope_1.clone(),
                witness: Some(bad_witness_ref),
            }
        )
        .is_err()
    );

    // Abort attempt 1 -> effect cancelled before release, 0 obligations created
    assert_eq!(
        submit(
            &mut machine,
            "abort-1",
            Command::AbortScope {
                scope_id: scope_1.clone(),
            }
        )
        .unwrap()
        .status,
        CommandReceiptStatus::Applied
    );
    assert_eq!(
        machine.projection().runs[run_id].scopes[&scope_1].status,
        ScopeStatus::ClosedAborted
    );
    assert!(machine.projection().runs[run_id].obligations.is_empty());

    // Open attempt 2 -> succeeds now that attempt 1 is ClosedAborted
    assert_eq!(
        submit(
            &mut machine,
            "open-2",
            Command::OpenScope {
                scope_id: scope_2.clone(),
                parent_scope: ROOT_SCOPE_ID.to_owned(),
                invocation_id: root_inv,
                invocation_path: vec![],
                definition_id: "main".to_owned(),
                region_path: vec![],
                site_id: "converge".to_owned(),
                scope_attempt: 2,
                requires_witness: true,
            }
        )
        .unwrap()
        .status,
        CommandReceiptStatus::Applied
    );

    // Commit attempt 2 with valid Satisfied witness -> succeeds!
    let sat_ref = machine
        .put_artifact(
            CRITERION_VERDICT_ARTIFACT_KIND,
            canonical_bytes(&CriterionVerdict::Satisfied {
                evidence: json!({"proof": "ok"}),
            })
            .unwrap(),
        )
        .unwrap();
    let good_witness_ref = machine
        .put_artifact(
            CULMINATION_WITNESS_ARTIFACT_KIND,
            canonical_bytes(&CulminationWitness {
                witness_version: CULMINATION_WITNESS_ARTIFACT_KIND.to_owned(),
                run_id: run_id.to_owned(),
                plan_id: plan.plan_id.clone(),
                scope_id: scope_2.clone(),
                scope_attempt: 2,
                candidate: cand_ref,
                verdict: sat_ref,
                verdict_value: CriterionVerdict::Satisfied {
                    evidence: json!({"proof": "ok"}),
                },
                independent_binding: true,
                body_providers: BTreeSet::from(["p-agent".to_owned()]),
                criterion_providers: BTreeSet::from(["p-oracle".to_owned()]),
            })
            .unwrap(),
        )
        .unwrap();
    assert_eq!(
        submit(
            &mut machine,
            "commit-2",
            Command::CommitScope {
                scope_id: scope_2.clone(),
                witness: Some(good_witness_ref.clone()),
            }
        )
        .unwrap()
        .status,
        CommandReceiptStatus::Applied
    );
    assert_eq!(
        machine.projection().runs[run_id].scopes[&scope_2].status,
        ScopeStatus::ClosedCommitted
    );
    assert_eq!(
        machine.projection().runs[run_id].scopes[&scope_2].witness,
        Some(good_witness_ref)
    );
    machine.verify_replay().unwrap();
}
