//! Executable bisimulation refinement test bridging the SMT-LIB2 formal model
//! (`formal/smt/{effect_laws,culmination_laws}.smt2`) to `telic_core::Machine`.
//!
//! Every transition in `AbstractSpec` mirrors the exact guards proved inductively
//! in Z3. Each test executes `AbstractSpec` and `telic_core::Machine` in lockstep,
//! asserting commuting-diagram state equivalence after every step, identical
//! rejection on illegal transitions, `Machine::verify_replay()`, and canonical
//! `MachineSnapshot` / `MachineRootParts` restore equivalence.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use telic_core::{
    COMMAND_VERSION, CRITERION_VERDICT_ARTIFACT_KIND, CULMINATION_WITNESS_ARTIFACT_KIND, Command,
    CommandEnvelope, CommandReceiptStatus, ComponentContract, ConvergenceSpec, CriterionVerdict,
    CulminationWitness, Definition, DispatchPolicy, EFFECT_ARGS_ARTIFACT_KIND,
    EFFECT_SCHEMA_VERSION, EXECUTION_BINDING_ARTIFACT_KIND, EffectContract, EffectPhase,
    EffectProfile, EffectTransition, Expression, IR_VERSION, InitialAttemptSpec,
    MAX_SCOPE_ATTEMPTS, Machine, MachineSnapshot, MutationKind, Operation, PlanCandidate,
    ROOT_SCOPE_ID, RUN_INPUT_ARTIFACT_KIND, ReconciliationMode, ReconciliationResolution, Region,
    SCOPE_CANDIDATE_ARTIFACT_KIND, ScopeCriterion, ScopeStatus, SealedPlan, Step,
    VerdictFingerprint, WorldOutcome, canonical_bytes, content_id, effect_intent_id,
    plan_invocation_id, plan_scope_id_for_attempt, seal_plan,
};

// =============================================================================
// Minimal Abstract Formal Specification State Machine
// Mirrors `formal/smt/effect_laws.smt2` and `formal/smt/culmination_laws.smt2`.
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AbstractVerdict {
    Satisfied,
    Violated,
    Inconclusive,
}

#[derive(Debug, Clone)]
struct AbstractWitness {
    run_id: String,
    plan_id: String,
    scope_id: String,
    scope_attempt: u32,
    verdict: AbstractVerdict,
    independent_binding: bool,
    body_providers: BTreeSet<String>,
    criterion_providers: BTreeSet<String>,
}

#[derive(Debug, Clone)]
struct AbstractScope {
    attempt: u32,
    requires_witness: bool,
    status: ScopeStatus,
    witness_present: bool,
    obligations_created: u32,
}

#[derive(Debug, Clone)]
struct AbstractEffect {
    owner_scope: String,
    mutating: bool,
    on_scope_commit: bool,
    phase: EffectPhase,
    world_outcome: WorldOutcome,
    obligation_count: u32,
}

/// Abstract state machine implementing the exact SMT-LIB2 transition relation.
#[derive(Debug, Clone)]
struct AbstractSpec {
    run_id: String,
    plan_id: String,
    max_attempts: u32,
    scopes: BTreeMap<String, AbstractScope>,
    attempt_to_scope: BTreeMap<u32, String>,
    effects: BTreeMap<String, AbstractEffect>,
}

impl AbstractSpec {
    fn new(run_id: &str, plan_id: &str, max_attempts: u32) -> Self {
        assert!((1..=MAX_SCOPE_ATTEMPTS).contains(&max_attempts));
        Self {
            run_id: run_id.to_owned(),
            plan_id: plan_id.to_owned(),
            max_attempts,
            scopes: BTreeMap::new(),
            attempt_to_scope: BTreeMap::new(),
            effects: BTreeMap::new(),
        }
    }

    /// Mirrors `T_OpenAttempt` in `culmination_laws.smt2`.
    fn open_scope(
        &mut self,
        scope_id: &str,
        attempt: u32,
        requires_witness: bool,
    ) -> Result<(), &'static str> {
        if attempt == 0 || attempt > self.max_attempts || attempt > MAX_SCOPE_ATTEMPTS {
            return Err("attempt out of bounds");
        }
        if self.scopes.contains_key(scope_id) || self.attempt_to_scope.contains_key(&attempt) {
            return Err("scope attempt already exists");
        }
        if attempt > 1 {
            let prev_id = self
                .attempt_to_scope
                .get(&(attempt - 1))
                .ok_or("previous attempt missing")?;
            let prev = &self.scopes[prev_id];
            if prev.status != ScopeStatus::ClosedAborted {
                return Err("previous attempt not aborted");
            }
        }
        self.scopes.insert(
            scope_id.to_owned(),
            AbstractScope {
                attempt,
                requires_witness,
                status: ScopeStatus::Open,
                witness_present: false,
                obligations_created: 0,
            },
        );
        self.attempt_to_scope.insert(attempt, scope_id.to_owned());
        self.assert_invariants();
        Ok(())
    }

    /// Mirrors `T_ProposeEffect` in `effect_laws.smt2`.
    fn propose_effect(
        &mut self,
        intent_id: &str,
        owner_scope: &str,
        mutating: bool,
        on_scope_commit: bool,
    ) -> Result<(), &'static str> {
        if self.effects.contains_key(intent_id) {
            return Err("effect already exists");
        }
        let scope = self.scopes.get(owner_scope).ok_or("owner scope missing")?;
        if scope.status != ScopeStatus::Open {
            return Err("owner scope not open");
        }
        self.effects.insert(
            intent_id.to_owned(),
            AbstractEffect {
                owner_scope: owner_scope.to_owned(),
                mutating,
                on_scope_commit,
                phase: EffectPhase::Admitted,
                world_outcome: WorldOutcome::Unobserved,
                obligation_count: 0,
            },
        );
        self.assert_invariants();
        Ok(())
    }

    /// Mirrors `Admitted -> Prepared`.
    fn prepare_effect(&mut self, intent_id: &str) -> Result<(), &'static str> {
        let eff = self.effects.get_mut(intent_id).ok_or("effect missing")?;
        if eff.phase != EffectPhase::Admitted {
            return Err("effect not admitted");
        }
        eff.phase = EffectPhase::Prepared;
        self.assert_invariants();
        Ok(())
    }

    /// Mirrors `T_AuthorizeRelease` guards in `effect_laws.smt2`.
    fn authorize_release(&mut self, intent_id: &str) -> Result<(), &'static str> {
        let eff = self.effects.get(intent_id).ok_or("effect missing")?;
        let owner_status = self.scopes[&eff.owner_scope].status;
        if eff.mutating && eff.on_scope_commit && owner_status != ScopeStatus::ClosedCommitted {
            return Err("cannot release uncommitted on_scope_commit mutation");
        }
        if !matches!(eff.phase, EffectPhase::Admitted | EffectPhase::Prepared) {
            return Err("effect not pre-release");
        }
        let eff = self.effects.get_mut(intent_id).ok_or("effect missing")?;
        eff.phase = EffectPhase::ReleaseAuthorized;
        self.assert_invariants();
        Ok(())
    }

    /// Mirrors `T_CommitScope` in `effect_laws.smt2` and `culmination_laws.smt2`.
    fn commit_scope(
        &mut self,
        scope_id: &str,
        witness: Option<&AbstractWitness>,
    ) -> Result<(), &'static str> {
        let scope = self.scopes.get(scope_id).ok_or("scope missing")?;
        if scope.status != ScopeStatus::Open {
            return Err("scope not open");
        }
        if scope.requires_witness {
            let w = witness.ok_or("witness required")?;
            if w.verdict != AbstractVerdict::Satisfied
                || w.run_id != self.run_id
                || w.plan_id != self.plan_id
                || w.scope_id != scope_id
                || w.scope_attempt != scope.attempt
            {
                return Err("witness rejected");
            }
            if w.independent_binding && !w.body_providers.is_disjoint(&w.criterion_providers) {
                return Err("independent binding violated");
            }
        }

        let mut new_obligations = 0u32;
        for eff in self.effects.values_mut() {
            if eff.owner_scope == scope_id
                && eff.on_scope_commit
                && matches!(eff.phase, EffectPhase::Admitted | EffectPhase::Prepared)
                && eff.obligation_count == 0
            {
                eff.obligation_count = 1;
                new_obligations += 1;
            }
        }
        let scope = self.scopes.get_mut(scope_id).ok_or("scope missing")?;
        scope.status = ScopeStatus::ClosedCommitted;
        scope.witness_present = witness.is_some();
        scope.obligations_created += new_obligations;
        self.assert_invariants();
        Ok(())
    }

    /// Mirrors `T_AbortScope` in `effect_laws.smt2` and `culmination_laws.smt2`.
    fn abort_scope(&mut self, scope_id: &str) -> Result<(), &'static str> {
        let scope = self.scopes.get(scope_id).ok_or("scope missing")?;
        if scope.status != ScopeStatus::Open {
            return Err("scope not open");
        }
        for eff in self.effects.values_mut() {
            if eff.owner_scope == scope_id
                && matches!(eff.phase, EffectPhase::Admitted | EffectPhase::Prepared)
            {
                eff.phase = EffectPhase::CancelledBeforeRelease;
                eff.world_outcome = WorldOutcome::NotApplied;
            }
        }
        let scope = self.scopes.get_mut(scope_id).ok_or("scope missing")?;
        scope.status = ScopeStatus::ClosedAborted;
        self.assert_invariants();
        Ok(())
    }

    /// Mirrors `T_StartDispatch` in `effect_laws.smt2`.
    fn start_dispatch(&mut self, intent_id: &str) -> Result<(), &'static str> {
        let eff = self.effects.get_mut(intent_id).ok_or("effect missing")?;
        if eff.phase != EffectPhase::ReleaseAuthorized {
            return Err("effect not release authorized");
        }
        eff.phase = EffectPhase::DispatchStarted;
        self.assert_invariants();
        Ok(())
    }

    /// Mirrors `T_ObserveOutcome` in `effect_laws.smt2`.
    fn observe_outcome(
        &mut self,
        intent_id: &str,
        outcome: WorldOutcome,
    ) -> Result<(), &'static str> {
        let eff = self.effects.get_mut(intent_id).ok_or("effect missing")?;
        if eff.phase != EffectPhase::DispatchStarted || outcome == WorldOutcome::Unobserved {
            return Err("effect not dispatch started");
        }
        eff.world_outcome = outcome;
        self.assert_invariants();
        Ok(())
    }

    /// Mirrors `T_ReconcileUnknown` in `effect_laws.smt2`.
    fn reconcile(&mut self, intent_id: &str, applied: bool) -> Result<(), &'static str> {
        let eff = self.effects.get_mut(intent_id).ok_or("effect missing")?;
        if eff.world_outcome != WorldOutcome::Unknown {
            return Err("effect not unknown");
        }
        eff.world_outcome = if applied {
            WorldOutcome::Applied
        } else {
            WorldOutcome::NotApplied
        };
        self.assert_invariants();
        Ok(())
    }

    /// Checks all five dynamic invariants proved in Z3.
    fn assert_invariants(&self) {
        // 1. NoUncommittedMutationDispatch & 2. AtMostOnceObligationPerIntent
        for eff in self.effects.values() {
            let owner = &self.scopes[&eff.owner_scope];
            if eff.mutating
                && eff.on_scope_commit
                && matches!(owner.status, ScopeStatus::Open | ScopeStatus::ClosedAborted)
            {
                assert!(
                    !matches!(
                        eff.phase,
                        EffectPhase::ReleaseAuthorized | EffectPhase::DispatchStarted
                    ),
                    "Theorem 1 violated: uncommitted mutation released"
                );
            }
            assert!(
                eff.obligation_count <= 1,
                "Theorem 2 violated: >1 obligation for single intent"
            );
        }
        // 3. WitnessSoundness, 4. AbortedAttemptZeroObligations, 5. MonotonicAttemptProgression
        for (scope_id, scope) in &self.scopes {
            assert!(
                (1..=self.max_attempts).contains(&scope.attempt)
                    && scope.attempt <= MAX_SCOPE_ATTEMPTS,
                "Theorem 5 violated: attempt out of bounds"
            );
            if scope.attempt > 1 {
                let prev = &self.scopes[&self.attempt_to_scope[&(scope.attempt - 1)]];
                assert_eq!(
                    prev.status,
                    ScopeStatus::ClosedAborted,
                    "Theorem 5 violated: prior attempt not aborted"
                );
            }
            if scope.status == ScopeStatus::ClosedCommitted && scope.requires_witness {
                assert!(scope.witness_present, "Theorem 3 violated: missing witness");
            }
            if scope.status == ScopeStatus::ClosedAborted {
                assert_eq!(
                    scope.obligations_created, 0,
                    "Theorem 4 violated: aborted scope created obligations"
                );
                for eff in self.effects.values().filter(|e| e.owner_scope == *scope_id) {
                    assert_eq!(
                        eff.phase,
                        EffectPhase::CancelledBeforeRelease,
                        "Theorem 4 violated: aborted scope left active effect"
                    );
                }
            }
        }
    }
}

// =============================================================================
// Bisimulation Abstraction Check: alpha(Machine) == AbstractSpec
// =============================================================================

fn assert_bisimulation(spec: &AbstractSpec, machine: &Machine, run_id: &str) {
    spec.assert_invariants();
    let run = &machine.projection().runs[run_id];

    // Check every scope in AbstractSpec matches Machine's projection
    for (scope_id, abs_scope) in &spec.scopes {
        let concrete = run
            .scopes
            .get(scope_id)
            .expect("concrete Machine must contain abstract scope");
        assert_eq!(concrete.status, abs_scope.status, "scope status mismatch");
        assert_eq!(
            concrete.scope_attempt, abs_scope.attempt,
            "scope attempt mismatch"
        );
        assert_eq!(
            concrete.requires_witness, abs_scope.requires_witness,
            "requires_witness mismatch"
        );
        assert_eq!(
            concrete.witness.is_some(),
            abs_scope.witness_present,
            "witness presence mismatch"
        );
    }

    // Check every effect in AbstractSpec matches Machine's projection & obligations
    for (intent_id, abs_eff) in &spec.effects {
        let concrete = run
            .effects
            .get(intent_id)
            .expect("concrete Machine must contain abstract effect");
        assert_eq!(concrete.phase, abs_eff.phase, "effect phase mismatch");
        assert_eq!(
            concrete.outcome, abs_eff.world_outcome,
            "effect world_outcome mismatch"
        );
        assert_eq!(
            concrete.scope_id, abs_eff.owner_scope,
            "effect owner scope mismatch"
        );
        let obl_count = run
            .obligations
            .values()
            .filter(|o| o.intent_id == *intent_id)
            .count();
        assert_eq!(
            u32::try_from(obl_count).expect("obligation count fits u32"),
            abs_eff.obligation_count,
            "obligation count mismatch for intent {intent_id}"
        );
    }
}

// =============================================================================
// Test Harness Helpers
// =============================================================================

fn build_converging_plan(max_attempts: u32) -> SealedPlan {
    let candidate = PlanCandidate {
        ir_version: IR_VERSION.to_owned(),
        name: "formal-refinement".to_owned(),
        entry: "main".to_owned(),
        components: vec![ComponentContract {
            id: "verify".to_owned(),
            input_schema: Value::Bool(true),
            output_schema: Value::Bool(true),
            output_artifact_kind: "telic.test-output/1".to_owned(),
            requirements: BTreeMap::new(),
        }],
        effects: vec![EffectContract {
            id: "publish".to_owned(),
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
                                max_attempts,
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
            },
            Definition {
                id: "check".to_owned(),
                input_schema: Value::Bool(true),
                output_schema: Value::Bool(true),
                body: Region {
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
            },
        ],
        metadata: BTreeMap::new(),
    };
    seal_plan(candidate).expect("converging plan seals")
}

fn start_machine(plan: &SealedPlan, run_id: &str) -> (Machine, telic_core::ArtifactRef, String) {
    let mut machine = Machine::new();
    machine.insert_plan(plan.clone()).unwrap();
    let binding_ref = machine
        .put_artifact(
            EXECUTION_BINDING_ARTIFACT_KIND,
            canonical_bytes(&json!({"binding": true})).unwrap(),
        )
        .unwrap();
    let input_ref = machine
        .put_artifact(
            RUN_INPUT_ARTIFACT_KIND,
            canonical_bytes(&json!({})).unwrap(),
        )
        .unwrap();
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
            actor: "actor:refinement".to_owned(),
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
    (machine, binding_ref, root_inv)
}

fn submit(
    machine: &mut Machine,
    run_id: &str,
    tag: &str,
    command: Command,
) -> telic_core::Result<CommandReceiptStatus> {
    let pre = machine.projection().runs[run_id].precondition_token();
    machine
        .submit(CommandEnvelope {
            command_version: COMMAND_VERSION.to_owned(),
            command_id: content_id(COMMAND_VERSION, &(run_id, tag)).unwrap(),
            actor: "actor:refinement".to_owned(),
            run_id: run_id.to_owned(),
            expected_precondition: Some(pre),
            command,
        })
        .map(|r| r.status)
}

#[allow(clippy::too_many_arguments)]
fn stage_witness(
    machine: &mut Machine,
    run_id: &str,
    plan_id: &str,
    scope_id: &str,
    scope_attempt: u32,
    verdict_value: CriterionVerdict,
    body_providers: BTreeSet<String>,
    criterion_providers: BTreeSet<String>,
) -> (telic_core::ArtifactRef, AbstractWitness) {
    let cand_ref = machine
        .put_artifact(
            SCOPE_CANDIDATE_ARTIFACT_KIND,
            canonical_bytes(&json!({"attempt": scope_attempt})).unwrap(),
        )
        .unwrap();
    let verdict_ref = machine
        .put_artifact(
            CRITERION_VERDICT_ARTIFACT_KIND,
            canonical_bytes(&verdict_value).unwrap(),
        )
        .unwrap();
    let abs_verdict = match &verdict_value {
        CriterionVerdict::Satisfied { .. } => AbstractVerdict::Satisfied,
        CriterionVerdict::Violated { .. } => AbstractVerdict::Violated,
        CriterionVerdict::Inconclusive { .. } => AbstractVerdict::Inconclusive,
    };
    let witness_ref = machine
        .put_artifact(
            CULMINATION_WITNESS_ARTIFACT_KIND,
            canonical_bytes(&CulminationWitness {
                witness_version: CULMINATION_WITNESS_ARTIFACT_KIND.to_owned(),
                run_id: run_id.to_owned(),
                plan_id: plan_id.to_owned(),
                scope_id: scope_id.to_owned(),
                scope_attempt,
                candidate: cand_ref,
                verdict: verdict_ref,
                verdict_value,
                independent_binding: true,
                body_providers: body_providers.clone(),
                criterion_providers: criterion_providers.clone(),
            })
            .unwrap(),
        )
        .unwrap();
    let abs = AbstractWitness {
        run_id: run_id.to_owned(),
        plan_id: plan_id.to_owned(),
        scope_id: scope_id.to_owned(),
        scope_attempt,
        verdict: abs_verdict,
        independent_binding: true,
        body_providers,
        criterion_providers,
    };
    (witness_ref, abs)
}

// =============================================================================
// Refinement Tests
// =============================================================================

#[test]
#[allow(clippy::too_many_lines)]
fn bisimulation_multi_attempt_convergence_and_reconciliation_refines_machine() {
    let plan = build_converging_plan(2);
    let run_id = "run:formal-refinement-converge";
    let (mut machine, binding_ref, root_inv) = start_machine(&plan, run_id);
    let mut spec = AbstractSpec::new(run_id, &plan.plan_id, 2);
    assert_bisimulation(&spec, &machine, run_id);

    let scope_1 =
        plan_scope_id_for_attempt(run_id, &plan.plan_id, &root_inv, "main", &[0], 1).unwrap();
    let scope_2 =
        plan_scope_id_for_attempt(run_id, &plan.plan_id, &root_inv, "main", &[0], 2).unwrap();
    let args_ref = machine
        .put_artifact(
            EFFECT_ARGS_ARTIFACT_KIND,
            canonical_bytes(&json!({})).unwrap(),
        )
        .unwrap();

    // Step 1: Open attempt 1
    assert!(spec.open_scope(&scope_1, 1, true).is_ok());
    assert_eq!(
        submit(
            &mut machine,
            run_id,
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
        .unwrap(),
        CommandReceiptStatus::Applied
    );
    assert_bisimulation(&spec, &machine, run_id);

    // Step 2: Propose & prepare mutating on_scope_commit effect inside attempt 1
    let intent_1 = effect_intent_id(&telic_core::EffectIntentIdentityInput {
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
    assert!(spec.propose_effect(&intent_1, &scope_1, true, true).is_ok());
    assert_eq!(
        submit(
            &mut machine,
            run_id,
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
        .unwrap(),
        CommandReceiptStatus::Applied
    );
    assert_bisimulation(&spec, &machine, run_id);

    assert!(spec.prepare_effect(&intent_1).is_ok());
    assert_eq!(
        submit(
            &mut machine,
            run_id,
            "prepare-1",
            Command::TransitionEffect {
                intent_id: intent_1.clone(),
                transition: EffectTransition::Prepare,
            }
        )
        .unwrap(),
        CommandReceiptStatus::Applied
    );
    assert_bisimulation(&spec, &machine, run_id);

    // Step 3 (Negative lockstep): Cannot authorize release or start dispatch while scope 1 is Open
    assert!(spec.authorize_release(&intent_1).is_err());
    assert!(
        submit(
            &mut machine,
            run_id,
            "bad-release-1",
            Command::TransitionEffect {
                intent_id: intent_1.clone(),
                transition: EffectTransition::AuthorizeRelease,
            }
        )
        .is_err()
    );
    assert!(spec.start_dispatch(&intent_1).is_err());
    assert!(
        submit(
            &mut machine,
            run_id,
            "bad-dispatch-1",
            Command::TransitionEffect {
                intent_id: intent_1.clone(),
                transition: EffectTransition::StartDispatch,
            }
        )
        .is_err()
    );
    assert_bisimulation(&spec, &machine, run_id);

    // Step 4 (Negative lockstep): Witnessless commit rejected by both
    assert!(spec.commit_scope(&scope_1, None).is_err());
    assert!(
        submit(
            &mut machine,
            run_id,
            "bad-commit-none",
            Command::CommitScope {
                scope_id: scope_1.clone(),
                witness: None,
            }
        )
        .is_err()
    );

    // Step 5 (Negative lockstep): Violated witness rejected by both
    let (violated_ref, violated_abs) = stage_witness(
        &mut machine,
        run_id,
        &plan.plan_id,
        &scope_1,
        1,
        CriterionVerdict::Violated {
            fingerprint: VerdictFingerprint {
                law: "inv-1".to_owned(),
                checkpoint: "cp-1".to_owned(),
                code: "bad_patch".to_owned(),
            },
            counterexample: json!({"line": 7}),
            diagnostics: Some("invariant violated".to_owned()),
        },
        BTreeSet::from(["provider:body".to_owned()]),
        BTreeSet::from(["provider:oracle".to_owned()]),
    );
    assert!(spec.commit_scope(&scope_1, Some(&violated_abs)).is_err());
    assert!(
        submit(
            &mut machine,
            run_id,
            "bad-commit-violated",
            Command::CommitScope {
                scope_id: scope_1.clone(),
                witness: Some(violated_ref),
            }
        )
        .is_err()
    );

    // Step 6 (Negative lockstep): Overlapping providers rejected under independent_binding
    let (overlap_ref, overlap_abs) = stage_witness(
        &mut machine,
        run_id,
        &plan.plan_id,
        &scope_1,
        1,
        CriterionVerdict::Satisfied {
            evidence: json!({"ok": true}),
        },
        BTreeSet::from(["provider:shared".to_owned()]),
        BTreeSet::from(["provider:shared".to_owned()]),
    );
    assert!(spec.commit_scope(&scope_1, Some(&overlap_abs)).is_err());
    assert!(
        submit(
            &mut machine,
            run_id,
            "bad-commit-overlap",
            Command::CommitScope {
                scope_id: scope_1.clone(),
                witness: Some(overlap_ref),
            }
        )
        .is_err()
    );
    assert_bisimulation(&spec, &machine, run_id);

    // Step 7: Abort attempt 1 -> effect cancelled before release, 0 obligations
    assert!(spec.abort_scope(&scope_1).is_ok());
    assert_eq!(
        submit(
            &mut machine,
            run_id,
            "abort-1",
            Command::AbortScope {
                scope_id: scope_1.clone(),
            }
        )
        .unwrap(),
        CommandReceiptStatus::Applied
    );
    assert_bisimulation(&spec, &machine, run_id);

    // Step 8: Open attempt 2 -> succeeds now that attempt 1 is ClosedAborted
    assert!(spec.open_scope(&scope_2, 2, true).is_ok());
    assert_eq!(
        submit(
            &mut machine,
            run_id,
            "open-2",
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
        .unwrap(),
        CommandReceiptStatus::Applied
    );
    assert_bisimulation(&spec, &machine, run_id);

    // Step 9: Stage & prepare mutating effect inside attempt 2
    let intent_2 = effect_intent_id(&telic_core::EffectIntentIdentityInput {
        run_id,
        plan_id: &plan.plan_id,
        invocation_id: &root_inv,
        site_id: "e1",
        scope_id: &scope_2,
        occurrence: "1",
        args: &args_ref,
        effect_schema_version: EFFECT_SCHEMA_VERSION,
    })
    .unwrap();
    assert!(spec.propose_effect(&intent_2, &scope_2, true, true).is_ok());
    assert_eq!(
        submit(
            &mut machine,
            run_id,
            "propose-2",
            Command::ProposeEffect {
                scope_id: scope_2.clone(),
                invocation_id: root_inv,
                invocation_path: vec![],
                definition_id: "main".to_owned(),
                region_path: vec![0],
                site_id: "e1".to_owned(),
                occurrence: "1".to_owned(),
                operation: "publish".to_owned(),
                args: args_ref,
                execution_binding: binding_ref,
                occurrence_binding: content_id("telic.test-occ/1", &(run_id, 2)).unwrap(),
            }
        )
        .unwrap(),
        CommandReceiptStatus::Applied
    );
    assert!(spec.prepare_effect(&intent_2).is_ok());
    assert_eq!(
        submit(
            &mut machine,
            run_id,
            "prepare-2",
            Command::TransitionEffect {
                intent_id: intent_2.clone(),
                transition: EffectTransition::Prepare,
            }
        )
        .unwrap(),
        CommandReceiptStatus::Applied
    );
    assert_bisimulation(&spec, &machine, run_id);

    // Step 10: Commit attempt 2 with valid Satisfied witness -> 1 obligation created
    let (sat_ref, sat_abs) = stage_witness(
        &mut machine,
        run_id,
        &plan.plan_id,
        &scope_2,
        2,
        CriterionVerdict::Satisfied {
            evidence: json!({"smt": "unsat", "tests": "pass"}),
        },
        BTreeSet::from(["provider:body".to_owned()]),
        BTreeSet::from(["provider:oracle".to_owned()]),
    );
    assert!(spec.commit_scope(&scope_2, Some(&sat_abs)).is_ok());
    assert_eq!(
        submit(
            &mut machine,
            run_id,
            "commit-2",
            Command::CommitScope {
                scope_id: scope_2.clone(),
                witness: Some(sat_ref),
            }
        )
        .unwrap(),
        CommandReceiptStatus::Applied
    );
    assert_bisimulation(&spec, &machine, run_id);

    // Step 11: Authorize release -> Dispatch -> Unknown -> Reconcile Applied (obligation stays exactly 1)
    assert!(spec.authorize_release(&intent_2).is_ok());
    assert_eq!(
        submit(
            &mut machine,
            run_id,
            "authorize-2",
            Command::TransitionEffect {
                intent_id: intent_2.clone(),
                transition: EffectTransition::AuthorizeRelease,
            }
        )
        .unwrap(),
        CommandReceiptStatus::Applied
    );
    assert_bisimulation(&spec, &machine, run_id);

    assert!(spec.start_dispatch(&intent_2).is_ok());
    assert_eq!(
        submit(
            &mut machine,
            run_id,
            "dispatch-2",
            Command::TransitionEffect {
                intent_id: intent_2.clone(),
                transition: EffectTransition::StartDispatch,
            }
        )
        .unwrap(),
        CommandReceiptStatus::Applied
    );
    assert_bisimulation(&spec, &machine, run_id);

    assert!(
        spec.observe_outcome(&intent_2, WorldOutcome::Unknown)
            .is_ok()
    );
    assert_eq!(
        submit(
            &mut machine,
            run_id,
            "unknown-2",
            Command::TransitionEffect {
                intent_id: intent_2.clone(),
                transition: EffectTransition::Observe(WorldOutcome::Unknown),
            }
        )
        .unwrap(),
        CommandReceiptStatus::Applied
    );
    assert_bisimulation(&spec, &machine, run_id);

    assert!(spec.reconcile(&intent_2, true).is_ok());
    assert_eq!(
        submit(
            &mut machine,
            run_id,
            "reconcile-2",
            Command::TransitionEffect {
                intent_id: intent_2,
                transition: EffectTransition::Reconcile(ReconciliationResolution::ResolvedApplied),
            }
        )
        .unwrap(),
        CommandReceiptStatus::Applied
    );
    assert_bisimulation(&spec, &machine, run_id);

    // Step 12: Replay verification & pinned root-parts round-trip equivalence
    machine.verify_replay().expect("full replay verifies");
    let snapshot = machine.snapshot();
    let root_parts = snapshot.root_parts().expect("root parts derive");
    let rebuilt_snapshot =
        MachineSnapshot::from_root_parts(root_parts).expect("root parts reconstruct snapshot");
    let restored = Machine::restore(rebuilt_snapshot).expect("machine restores from root parts");
    restored.verify_replay().expect("restored replay verifies");
    assert_eq!(
        restored.authority_root().unwrap(),
        machine.authority_root().unwrap()
    );
    assert_eq!(restored.projection_root(), machine.projection_root());
    assert_bisimulation(&spec, &restored, run_id);
}

#[test]
#[allow(clippy::too_many_lines)]
fn negative_transitions_rejected_identically_by_spec_and_machine() {
    let plan = build_converging_plan(2);
    let run_id = "run:formal-refinement-negative";
    let (mut machine, _binding_ref, root_inv) = start_machine(&plan, run_id);
    let mut spec = AbstractSpec::new(run_id, &plan.plan_id, 2);

    let scope_1 =
        plan_scope_id_for_attempt(run_id, &plan.plan_id, &root_inv, "main", &[0], 1).unwrap();
    let scope_2 =
        plan_scope_id_for_attempt(run_id, &plan.plan_id, &root_inv, "main", &[0], 2).unwrap();
    let scope_3 =
        plan_scope_id_for_attempt(run_id, &plan.plan_id, &root_inv, "main", &[0], 3).unwrap();

    // 1. Opening attempt 2 before attempt 1 exists -> both reject
    assert!(spec.open_scope(&scope_2, 2, true).is_err());
    assert!(
        submit(
            &mut machine,
            run_id,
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

    // 2. Open attempt 1 validly
    assert!(spec.open_scope(&scope_1, 1, true).is_ok());
    assert_eq!(
        submit(
            &mut machine,
            run_id,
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
        .unwrap(),
        CommandReceiptStatus::Applied
    );

    // 3. Opening attempt 2 while attempt 1 is still Open -> both reject
    assert!(spec.open_scope(&scope_2, 2, true).is_err());
    assert!(
        submit(
            &mut machine,
            run_id,
            "open-2-while-1-open",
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

    // 4. Witness referencing wrong scope_id / attempt -> both reject
    let (wrong_scope_ref, wrong_scope_abs) = stage_witness(
        &mut machine,
        run_id,
        &plan.plan_id,
        &scope_2,
        2,
        CriterionVerdict::Satisfied {
            evidence: json!({"ok": true}),
        },
        BTreeSet::from(["provider:body".to_owned()]),
        BTreeSet::from(["provider:oracle".to_owned()]),
    );
    assert!(spec.commit_scope(&scope_1, Some(&wrong_scope_abs)).is_err());
    assert!(
        submit(
            &mut machine,
            run_id,
            "commit-wrong-scope-witness",
            Command::CommitScope {
                scope_id: scope_1.clone(),
                witness: Some(wrong_scope_ref),
            }
        )
        .is_err()
    );

    // 5. Commit attempt 1 validly, then reject double-commit and post-commit attempt 2
    let (sat_1_ref, sat_1_abs) = stage_witness(
        &mut machine,
        run_id,
        &plan.plan_id,
        &scope_1,
        1,
        CriterionVerdict::Satisfied {
            evidence: json!({"ok": true}),
        },
        BTreeSet::from(["provider:body".to_owned()]),
        BTreeSet::from(["provider:oracle".to_owned()]),
    );
    assert!(spec.commit_scope(&scope_1, Some(&sat_1_abs)).is_ok());
    assert_eq!(
        submit(
            &mut machine,
            run_id,
            "commit-1",
            Command::CommitScope {
                scope_id: scope_1.clone(),
                witness: Some(sat_1_ref.clone()),
            }
        )
        .unwrap(),
        CommandReceiptStatus::Applied
    );

    assert!(spec.commit_scope(&scope_1, Some(&sat_1_abs)).is_err());
    assert!(
        submit(
            &mut machine,
            run_id,
            "commit-1-twice",
            Command::CommitScope {
                scope_id: scope_1,
                witness: Some(sat_1_ref),
            }
        )
        .is_err()
    );

    assert!(spec.open_scope(&scope_2, 2, true).is_err());
    assert!(
        submit(
            &mut machine,
            run_id,
            "open-2-after-1-committed",
            Command::OpenScope {
                scope_id: scope_2,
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

    // 6. Opening attempt > max_attempts (attempt 3 when max_attempts == 2) -> both reject
    assert!(spec.open_scope(&scope_3, 3, true).is_err());
    assert!(
        submit(
            &mut machine,
            run_id,
            "open-3-over-max",
            Command::OpenScope {
                scope_id: scope_3,
                parent_scope: ROOT_SCOPE_ID.to_owned(),
                invocation_id: root_inv,
                invocation_path: vec![],
                definition_id: "main".to_owned(),
                region_path: vec![],
                site_id: "converge".to_owned(),
                scope_attempt: 3,
                requires_witness: true,
            }
        )
        .is_err()
    );

    assert_bisimulation(&spec, &machine, run_id);
    machine.verify_replay().unwrap();
}
