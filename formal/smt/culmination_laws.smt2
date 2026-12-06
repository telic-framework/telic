; =============================================================================
; Telic Semantic Kernel — Inductive Formal Proofs: Culmination & Convergence Laws
; =============================================================================
; Theorems proved inductively (Base Case + Inductive Step => unsat of negation):
;   3. WitnessSoundness
;      A criterion-guarded Scope (requires_witness == true) can transition to
;      ClosedCommitted only with a verified CulminationWitness whose
;      verdict_value is Satisfied and whose (run, plan, scope, attempt) tuple
;      matches the target Scope.
;   4. AbortedAttemptZeroObligations
;      Every ClosedAborted Scope attempt produces zero Obligations and
;      terminalizes all its pre-release Effects to CancelledBeforeRelease.
;   5. MonotonicAttemptProgression
;      scope_attempt is strictly bounded in 1..=max_attempts (<= 32), and
;      attempt k > 1 can open only after attempt k - 1 is ClosedAborted.
;   6. CriterionPurity
;      No Mutating effect, Wait, or nested criterion scope is reachable from
;      any Scope.criterion definition in a sealed Plan.
;   7. IndependentBindingDisjointness
;      When independent_binding == true, the provider_id and implementation_id
;      sets of Scope.body and Scope.criterion are strictly disjoint.
; =============================================================================

(set-logic ALL)

; =============================================================================
; PART A: Dynamic Scope Culmination & Bounded Convergence (Theorems 3, 4, 5)
; =============================================================================

(declare-datatypes ((ScopeStatus 0)) (
  ((ScopeAbsent) (ScopeOpen) (ScopeCommitted) (ScopeAborted))
))

(declare-datatypes ((VerdictKind 0)) (
  ((VerdictNone) (VerdictSatisfied) (VerdictViolated) (VerdictInconclusive))
))

(declare-datatypes ((EffectPhase 0)) (
  ((EffAbsent)
   (EffPrepared)
   (EffReleaseAuthorized)
   (EffCancelledBeforeRelease))
))

; Fixed Run and Plan context plus bounded convergence ceiling (1..=32).
(declare-const current_run Int)
(declare-const current_plan Int)
(declare-const max_attempts Int)
(assert (and (<= 1 max_attempts) (<= max_attempts 32)))

; Scope state indexed by attempt k : Int (for a fixed site in (current_run, current_plan)).
; A ScopeKey algebraic datatype is natively injective on (run, plan, attempt).
(declare-datatypes ((ScopeKey 0)) (
  ((MkScopeKey (sk_run Int) (sk_plan Int) (sk_attempt Int)))
))

; Pre-state arrays (indexed by attempt k, or effect id e)
(declare-const sc_status (Array Int ScopeStatus))
(declare-const sc_req_witness (Array Int Bool))
(declare-const sc_has_witness (Array Int Bool))
(declare-const sc_w_run (Array Int Int))
(declare-const sc_w_plan (Array Int Int))
(declare-const sc_w_scope (Array Int ScopeKey))
(declare-const sc_w_attempt (Array Int Int))
(declare-const sc_w_verdict (Array Int VerdictKind))
(declare-const sc_obligations (Array Int Int))

(declare-const ef_phase (Array Int EffectPhase))
(declare-const ef_attempt (Array Int Int))

; Post-state arrays
(declare-const sc_status_p (Array Int ScopeStatus))
(declare-const sc_req_witness_p (Array Int Bool))
(declare-const sc_has_witness_p (Array Int Bool))
(declare-const sc_w_run_p (Array Int Int))
(declare-const sc_w_plan_p (Array Int Int))
(declare-const sc_w_scope_p (Array Int ScopeKey))
(declare-const sc_w_attempt_p (Array Int Int))
(declare-const sc_w_verdict_p (Array Int VerdictKind))
(declare-const sc_obligations_p (Array Int Int))

(declare-const ef_phase_p (Array Int EffectPhase))
(declare-const ef_attempt_p (Array Int Int))

; --- Initial state -----------------------------------------------------------

(define-fun InitDyn () Bool
  (and
    (forall ((k Int))
      (and (= (select sc_status k) ScopeAbsent)
           (= (select sc_req_witness k) true)
           (= (select sc_has_witness k) false)
           (= (select sc_w_verdict k) VerdictNone)
           (= (select sc_obligations k) 0)))
    (forall ((e Int))
      (= (select ef_phase e) EffAbsent))))

; --- Theorems 3, 4, 5 as state predicates ------------------------------------

; Theorem 3: WitnessSoundness
(define-fun WitnessSoundness (
    (st (Array Int ScopeStatus))
    (rw (Array Int Bool))
    (hw (Array Int Bool))
    (wr (Array Int Int))
    (wp (Array Int Int))
    (ws (Array Int ScopeKey))
    (wa (Array Int Int))
    (wv (Array Int VerdictKind))) Bool
  (forall ((k Int))
    (=> (and (= (select st k) ScopeCommitted)
             (select rw k))
        (and (select hw k)
             (= (select wv k) VerdictSatisfied)
             (= (select wr k) current_run)
             (= (select wp k) current_plan)
             (= (select ws k) (MkScopeKey current_run current_plan k))
             (= (select wa k) k)))))

; Theorem 4: AbortedAttemptZeroObligations
(define-fun AbortedAttemptZeroObligations (
    (st (Array Int ScopeStatus))
    (ob (Array Int Int))
    (ep (Array Int EffectPhase))
    (ea (Array Int Int))) Bool
  (and
    (forall ((k Int))
      (=> (= (select st k) ScopeAborted)
          (= (select ob k) 0)))
    (forall ((e Int))
      (=> (and (not (= (select ep e) EffAbsent))
               (= (select st (select ea e)) ScopeAborted))
          (= (select ep e) EffCancelledBeforeRelease)))))

; Theorem 5: MonotonicAttemptProgression
(define-fun MonotonicAttemptProgression ((st (Array Int ScopeStatus))) Bool
  (and
    (forall ((k Int))
      (=> (not (= (select st k) ScopeAbsent))
          (and (<= 1 k) (<= k max_attempts) (<= max_attempts 32))))
    (forall ((k Int))
      (=> (and (> k 1) (not (= (select st k) ScopeAbsent)))
          (= (select st (- k 1)) ScopeAborted)))))

; Supporting inductive invariants (open attempts have 0 obligations and only
; EffPrepared effects; absent attempts have no non-absent effects).
(define-fun DynInv (
    (st (Array Int ScopeStatus))
    (rw (Array Int Bool))
    (hw (Array Int Bool))
    (wr (Array Int Int))
    (wp (Array Int Int))
    (ws (Array Int ScopeKey))
    (wa (Array Int Int))
    (wv (Array Int VerdictKind))
    (ob (Array Int Int))
    (ep (Array Int EffectPhase))
    (ea (Array Int Int))) Bool
  (and
    (WitnessSoundness st rw hw wr wp ws wa wv)
    (AbortedAttemptZeroObligations st ob ep ea)
    (MonotonicAttemptProgression st)
    (forall ((k Int))
      (=> (or (= (select st k) ScopeAbsent) (= (select st k) ScopeOpen))
          (= (select ob k) 0)))
    (forall ((e Int))
      (=> (not (= (select ep e) EffAbsent))
          (not (= (select st (select ea e)) ScopeAbsent))))
    (forall ((e Int))
      (=> (and (not (= (select ep e) EffAbsent))
               (= (select st (select ea e)) ScopeOpen))
          (= (select ep e) EffPrepared)))))

; --- Dynamic Transitions -----------------------------------------------------

(declare-const act_k Int)
(declare-const act_e Int)
(declare-const act_w_present Bool)
(declare-const act_w_run Int)
(declare-const act_w_plan Int)
(declare-const act_w_scope ScopeKey)
(declare-const act_w_attempt Int)
(declare-const act_w_verdict VerdictKind)
(declare-const act_staged_count Int)

(define-fun DynStutter () Bool
  (and (= sc_status_p sc_status)
       (= sc_req_witness_p sc_req_witness)
       (= sc_has_witness_p sc_has_witness)
       (= sc_w_run_p sc_w_run)
       (= sc_w_plan_p sc_w_plan)
       (= sc_w_scope_p sc_w_scope)
       (= sc_w_attempt_p sc_w_attempt)
       (= sc_w_verdict_p sc_w_verdict)
       (= sc_obligations_p sc_obligations)
       (= ef_phase_p ef_phase)
       (= ef_attempt_p ef_attempt)))

; T_OpenAttempt(act_k)
(define-fun T_OpenAttempt () Bool
  (and (<= 1 act_k)
       (<= act_k max_attempts)
       (= (select sc_status act_k) ScopeAbsent)
       (=> (> act_k 1) (= (select sc_status (- act_k 1)) ScopeAborted))
       (= sc_status_p (store sc_status act_k ScopeOpen))
       (= sc_req_witness_p sc_req_witness)
       (= sc_has_witness_p sc_has_witness)
       (= sc_w_run_p sc_w_run)
       (= sc_w_plan_p sc_w_plan)
       (= sc_w_scope_p sc_w_scope)
       (= sc_w_attempt_p sc_w_attempt)
       (= sc_w_verdict_p sc_w_verdict)
       (= sc_obligations_p sc_obligations)
       (= ef_phase_p ef_phase)
       (= ef_attempt_p ef_attempt)))

; T_StageEffect(act_e, act_k)
(define-fun T_StageEffect () Bool
  (and (= (select ef_phase act_e) EffAbsent)
       (= (select sc_status act_k) ScopeOpen)
       (= sc_status_p sc_status)
       (= sc_req_witness_p sc_req_witness)
       (= sc_has_witness_p sc_has_witness)
       (= sc_w_run_p sc_w_run)
       (= sc_w_plan_p sc_w_plan)
       (= sc_w_scope_p sc_w_scope)
       (= sc_w_attempt_p sc_w_attempt)
       (= sc_w_verdict_p sc_w_verdict)
       (= sc_obligations_p sc_obligations)
       (= ef_phase_p (store ef_phase act_e EffPrepared))
       (= ef_attempt_p (store ef_attempt act_e act_k))))

; T_CommitScope(act_k, witness...)
(define-fun T_CommitScope () Bool
  (and (= (select sc_status act_k) ScopeOpen)
       (<= 0 act_staged_count)
       ; Witness admission law
       (=> (select sc_req_witness act_k)
           (and act_w_present
                (= act_w_verdict VerdictSatisfied)
                (= act_w_run current_run)
                (= act_w_plan current_plan)
                (= act_w_scope (MkScopeKey current_run current_plan act_k))
                (= act_w_attempt act_k)))
       (= sc_status_p (store sc_status act_k ScopeCommitted))
       (= sc_req_witness_p sc_req_witness)
       (= sc_has_witness_p (store sc_has_witness act_k act_w_present))
       (= sc_w_run_p (store sc_w_run act_k act_w_run))
       (= sc_w_plan_p (store sc_w_plan act_k act_w_plan))
       (= sc_w_scope_p (store sc_w_scope act_k act_w_scope))
       (= sc_w_attempt_p (store sc_w_attempt act_k act_w_attempt))
       (= sc_w_verdict_p (store sc_w_verdict act_k act_w_verdict))
       (= sc_obligations_p (store sc_obligations act_k act_staged_count))
       (= ef_attempt_p ef_attempt)
       (forall ((e Int))
         (ite (and (= (select ef_attempt e) act_k)
                   (= (select ef_phase e) EffPrepared))
              (= (select ef_phase_p e) EffReleaseAuthorized)
              (= (select ef_phase_p e) (select ef_phase e))))))

; T_AbortScope(act_k)
(define-fun T_AbortScope () Bool
  (and (= (select sc_status act_k) ScopeOpen)
       (= sc_status_p (store sc_status act_k ScopeAborted))
       (= sc_req_witness_p sc_req_witness)
       (= sc_has_witness_p sc_has_witness)
       (= sc_w_run_p sc_w_run)
       (= sc_w_plan_p sc_w_plan)
       (= sc_w_scope_p sc_w_scope)
       (= sc_w_attempt_p sc_w_attempt)
       (= sc_w_verdict_p sc_w_verdict)
       (= sc_obligations_p sc_obligations)
       (= ef_attempt_p ef_attempt)
       (forall ((e Int))
         (ite (and (= (select ef_attempt e) act_k)
                   (= (select ef_phase e) EffPrepared))
              (= (select ef_phase_p e) EffCancelledBeforeRelease)
              (= (select ef_phase_p e) (select ef_phase e))))))

(define-fun DynStep () Bool
  (or T_OpenAttempt T_StageEffect T_CommitScope T_AbortScope DynStutter))

; --- Proof Obligations for Theorems 3, 4, 5 ----------------------------------

(echo "OBLIGATION culmination_laws::dynamic_base_case EXPECT unsat")
(push)
(assert InitDyn)
(assert (not (DynInv sc_status sc_req_witness sc_has_witness sc_w_run sc_w_plan
                     sc_w_scope sc_w_attempt sc_w_verdict sc_obligations ef_phase ef_attempt)))
(check-sat)
(pop)

(echo "OBLIGATION culmination_laws::WitnessSoundness_inductive EXPECT unsat")
(push)
(assert (DynInv sc_status sc_req_witness sc_has_witness sc_w_run sc_w_plan
                sc_w_scope sc_w_attempt sc_w_verdict sc_obligations ef_phase ef_attempt))
(assert DynStep)
(assert (not (WitnessSoundness sc_status_p sc_req_witness_p sc_has_witness_p
                               sc_w_run_p sc_w_plan_p sc_w_scope_p sc_w_attempt_p sc_w_verdict_p)))
(check-sat)
(pop)

(echo "OBLIGATION culmination_laws::AbortedAttemptZeroObligations_inductive EXPECT unsat")
(push)
(assert (DynInv sc_status sc_req_witness sc_has_witness sc_w_run sc_w_plan
                sc_w_scope sc_w_attempt sc_w_verdict sc_obligations ef_phase ef_attempt))
(assert DynStep)
(assert (not (AbortedAttemptZeroObligations sc_status_p sc_obligations_p ef_phase_p ef_attempt_p)))
(check-sat)
(pop)

(echo "OBLIGATION culmination_laws::MonotonicAttemptProgression_inductive EXPECT unsat")
(push)
(assert (DynInv sc_status sc_req_witness sc_has_witness sc_w_run sc_w_plan
                sc_w_scope sc_w_attempt sc_w_verdict sc_obligations ef_phase ef_attempt))
(assert DynStep)
(assert (not (MonotonicAttemptProgression sc_status_p)))
(check-sat)
(pop)

(echo "OBLIGATION culmination_laws::dynamic_full_inductive_closure EXPECT unsat")
(push)
(assert (DynInv sc_status sc_req_witness sc_has_witness sc_w_run sc_w_plan
                sc_w_scope sc_w_attempt sc_w_verdict sc_obligations ef_phase ef_attempt))
(assert DynStep)
(assert (not (DynInv sc_status_p sc_req_witness_p sc_has_witness_p sc_w_run_p sc_w_plan_p
                     sc_w_scope_p sc_w_attempt_p sc_w_verdict_p sc_obligations_p ef_phase_p ef_attempt_p)))
(check-sat)
(pop)

; =============================================================================
; PART B: Static Plan Sealing Laws (Theorems 6 & 7)
; =============================================================================

; --- Theorem 6: CriterionPurity ----------------------------------------------
; Model the finite DAG of definitions and their direct / transitive steps.
; Static sealing (`seal_plan`) checks every definition reachable from a
; Scope.criterion root:
;   - no direct Mutating effect,
;   - no direct Wait,
;   - no direct nested criterion scope,
;   - every invoked child definition is itself pure.
; We prove by induction on reachability depth d >= 0 that no impure operation
; is reachable at any depth from any criterion definition.

(declare-fun is_criterion_def (Int) Bool)
(declare-fun invokes (Int Int) Bool)
(declare-fun has_direct_mutating_effect (Int) Bool)
(declare-fun has_direct_wait (Int) Bool)
(declare-fun has_direct_nested_criterion (Int) Bool)

; Reachability at exact depth d: reach(root, target, d)
(declare-fun reach (Int Int Int) Bool)

; Sealing admission rules for criterion purity:
(define-fun SealCriterionPurityRules () Bool
  (and
    ; Criterion-marked definitions are closed under invocation
    (forall ((d1 Int) (d2 Int))
      (=> (and (is_criterion_def d1) (invokes d1 d2))
          (is_criterion_def d2)))
    ; No criterion-marked definition contains a direct impure operation
    (forall ((d Int))
      (=> (is_criterion_def d)
          (and (not (has_direct_mutating_effect d))
               (not (has_direct_wait d))
               (not (has_direct_nested_criterion d)))))
    ; Reachability base and inductive step
    (forall ((r Int) (t Int))
      (= (reach r t 0) (= r t)))
    (forall ((r Int) (t Int) (n Int))
      (=> (>= n 0)
          (= (reach r t (+ n 1))
             (exists ((m Int)) (and (reach r m n) (invokes m t))))))))

; Depth-indexed inductive invariant: every node reachable at depth n from a
; criterion definition is itself a criterion definition (hence impure-free).
(define-fun PureAtDepth ((n Int)) Bool
  (forall ((r Int) (t Int))
    (=> (and (is_criterion_def r) (reach r t n))
        (and (is_criterion_def t)
             (not (has_direct_mutating_effect t))
             (not (has_direct_wait t))
             (not (has_direct_nested_criterion t))))))

(echo "OBLIGATION culmination_laws::CriterionPurity_base EXPECT unsat")
(push)
(assert SealCriterionPurityRules)
(assert (not (PureAtDepth 0)))
(check-sat)
(pop)

(echo "OBLIGATION culmination_laws::CriterionPurity_inductive EXPECT unsat")
(push)
(declare-const depth_n Int)
(assert (>= depth_n 0))
(assert SealCriterionPurityRules)
(assert (PureAtDepth depth_n))
(assert (not (PureAtDepth (+ depth_n 1))))
(check-sat)
(pop)

; --- Theorem 7: IndependentBindingDisjointness -------------------------------
; When independent_binding == true for a criterion-guarded Scope:
;   - Static sealing enforces body_ops and criterion_ops are disjoint.
;   - Runtime binding admission enforces that the provider_id and
;     implementation_id sets resolved for body_ops and criterion_ops are
;     strictly disjoint.
; We prove that no operation pair (op_b in body, op_c in criterion) can share
; either a provider_id or an implementation_id.

(declare-const indep_binding Bool)
(declare-fun in_body_ops (Int) Bool)
(declare-fun in_crit_ops (Int) Bool)
(declare-fun op_provider (Int) Int)
(declare-fun op_impl (Int) Int)

; Admission guards enforced by seal_plan + CulminationWitness admission
(define-fun IndependentBindingAdmission () Bool
  (=> indep_binding
      (and
        ; Static operation-set disjointness
        (forall ((op Int)) (not (and (in_body_ops op) (in_crit_ops op))))
        ; Runtime provider & implementation set disjointness
        (forall ((ob Int) (oc Int))
          (=> (and (in_body_ops ob) (in_crit_ops oc))
              (and (not (= (op_provider ob) (op_provider oc)))
                   (not (= (op_impl ob) (op_impl oc)))))))))

(echo "OBLIGATION culmination_laws::IndependentBindingDisjointness EXPECT unsat")
(push)
(assert IndependentBindingAdmission)
(assert indep_binding)
; Negation: exist body op and criterion op sharing a provider OR implementation
(declare-const bad_ob Int)
(declare-const bad_oc Int)
(assert (in_body_ops bad_ob))
(assert (in_crit_ops bad_oc))
(assert (or (= (op_provider bad_ob) (op_provider bad_oc))
            (= (op_impl bad_ob) (op_impl bad_oc))))
(check-sat)
(pop)
