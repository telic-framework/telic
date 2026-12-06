; =============================================================================
; Telic Semantic Kernel — Inductive Formal Proofs: Effect Laws
; =============================================================================
; Theorems proved inductively (Base Case + Inductive Step => unsat of negation):
;   1. NoUncommittedMutationDispatch
;      No mutating `on_scope_commit` effect enters ReleaseAuthorized,
;      DispatchStarted, or Applied while its owning Scope is Open or
;      ClosedAborted.
;   2. AtMostOnceObligationPerIntent
;      Every effect intent creates at most one Obligation across all
;      transitions, retries, and reconciliations.
; =============================================================================

(set-logic ALL)

; --- Sorts / Datatypes -------------------------------------------------------

(declare-datatypes ((ScopeStatus 0)) (
  ((ScopeAbsent) (ScopeOpen) (ScopeCommitted) (ScopeAborted))
))

(declare-datatypes ((EffectPhase 0)) (
  ((EffAbsent)
   (EffAdmitted)
   (EffPrepared)
   (EffReleaseAuthorized)
   (EffDispatchStarted)
   (EffApplied)
   (EffNotApplied)
   (EffUnknown)
   (EffCancelledBeforeRelease))
))

(declare-datatypes ((MutationKind 0)) (
  ((Observational) (Mutating))
))

(declare-datatypes ((DispatchPolicy 0)) (
  ((Eager) (OnScopeCommit) (Explicit))
))

(define-fun is_released_or_beyond ((p EffectPhase)) Bool
  (or (= p EffReleaseAuthorized)
      (= p EffDispatchStarted)
      (= p EffApplied)
      (= p EffNotApplied)
      (= p EffUnknown)))

(define-fun is_pre_release ((p EffectPhase)) Bool
  (or (= p EffAdmitted) (= p EffPrepared)))

; --- Pre-state variables -----------------------------------------------------

(declare-const scope_status (Array Int ScopeStatus))
(declare-const eff_owner (Array Int Int))
(declare-const eff_phase (Array Int EffectPhase))
(declare-const eff_mutation (Array Int MutationKind))
(declare-const eff_dispatch (Array Int DispatchPolicy))
(declare-const obl_count (Array Int Int))
(declare-const obl_exists (Array Int Bool))

; --- Post-state variables ----------------------------------------------------

(declare-const scope_status_p (Array Int ScopeStatus))
(declare-const eff_owner_p (Array Int Int))
(declare-const eff_phase_p (Array Int EffectPhase))
(declare-const eff_mutation_p (Array Int MutationKind))
(declare-const eff_dispatch_p (Array Int DispatchPolicy))
(declare-const obl_count_p (Array Int Int))
(declare-const obl_exists_p (Array Int Bool))

; --- Initial state -----------------------------------------------------------

(define-fun Init () Bool
  (and
    (forall ((s Int))
      (or (and (= s 0) (= (select scope_status s) ScopeOpen))
          (and (not (= s 0)) (= (select scope_status s) ScopeAbsent))))
    (forall ((e Int))
      (and (= (select eff_phase e) EffAbsent)
           (= (select obl_count e) 0)
           (= (select obl_exists e) false)))))

; --- Safety Invariants -------------------------------------------------------

; Theorem 1: NoUncommittedMutationDispatch
(define-fun NoUncommittedMutationDispatch (
    (ss (Array Int ScopeStatus))
    (eo (Array Int Int))
    (ep (Array Int EffectPhase))
    (em (Array Int MutationKind))
    (ed (Array Int DispatchPolicy))) Bool
  (forall ((e Int))
    (=> (and (= (select em e) Mutating)
             (= (select ed e) OnScopeCommit)
             (or (= (select ss (select eo e)) ScopeOpen)
                 (= (select ss (select eo e)) ScopeAborted)))
        (not (is_released_or_beyond (select ep e))))))

; Theorem 2: AtMostOnceObligationPerIntent
(define-fun AtMostOnceObligationPerIntent (
    (oc (Array Int Int))
    (oe (Array Int Bool))) Bool
  (forall ((e Int))
    (and (<= 0 (select oc e))
         (<= (select oc e) 1)
         (= (select oe e) (= (select oc e) 1)))))

; Combined inductive invariant (adds structural well-formedness: absent effects
; have no obligations; non-absent effects belong to non-absent scopes)
(define-fun FullInv (
    (ss (Array Int ScopeStatus))
    (eo (Array Int Int))
    (ep (Array Int EffectPhase))
    (em (Array Int MutationKind))
    (ed (Array Int DispatchPolicy))
    (oc (Array Int Int))
    (oe (Array Int Bool))) Bool
  (and
    (NoUncommittedMutationDispatch ss eo ep em ed)
    (AtMostOnceObligationPerIntent oc oe)
    (forall ((e Int))
      (=> (= (select ep e) EffAbsent)
          (and (= (select oc e) 0) (= (select oe e) false))))
    (forall ((e Int))
      (=> (not (= (select ep e) EffAbsent))
          (not (= (select ss (select eo e)) ScopeAbsent))))))

; --- Transition relation -----------------------------------------------------

(declare-const act_scope Int)
(declare-const act_eff Int)
(declare-const act_mut MutationKind)
(declare-const act_disp DispatchPolicy)

(define-fun FrameUnchanged () Bool
  (and (= scope_status_p scope_status)
       (= eff_owner_p eff_owner)
       (= eff_phase_p eff_phase)
       (= eff_mutation_p eff_mutation)
       (= eff_dispatch_p eff_dispatch)
       (= obl_count_p obl_count)
       (= obl_exists_p obl_exists)))

; T1: OpenScope(act_scope)
(define-fun T_OpenScope () Bool
  (and (= (select scope_status act_scope) ScopeAbsent)
       (= scope_status_p (store scope_status act_scope ScopeOpen))
       (= eff_owner_p eff_owner)
       (= eff_phase_p eff_phase)
       (= eff_mutation_p eff_mutation)
       (= eff_dispatch_p eff_dispatch)
       (= obl_count_p obl_count)
       (= obl_exists_p obl_exists)))

; T2: ProposeEffect(act_eff, act_scope, act_mut, act_disp)
(define-fun T_ProposeEffect () Bool
  (and (= (select eff_phase act_eff) EffAbsent)
       (= (select scope_status act_scope) ScopeOpen)
       (= scope_status_p scope_status)
       (= eff_owner_p (store eff_owner act_eff act_scope))
       (= eff_phase_p (store eff_phase act_eff EffPrepared))
       (= eff_mutation_p (store eff_mutation act_eff act_mut))
       (= eff_dispatch_p (store eff_dispatch act_eff act_disp))
       (= obl_count_p obl_count)
       (= obl_exists_p obl_exists)))

; T3: AuthorizeEagerObservation(act_eff)
; Only Observational + Eager effects may authorize release while scope is Open.
(define-fun T_AuthorizeEagerObservation () Bool
  (and (is_pre_release (select eff_phase act_eff))
       (= (select eff_mutation act_eff) Observational)
       (= (select eff_dispatch act_eff) Eager)
       (= scope_status_p scope_status)
       (= eff_owner_p eff_owner)
       (= eff_phase_p (store eff_phase act_eff EffReleaseAuthorized))
       (= eff_mutation_p eff_mutation)
       (= eff_dispatch_p eff_dispatch)
       (= obl_count_p obl_count)
       (= obl_exists_p obl_exists)))

; T4: CommitScope(act_scope)
; Transitions ScopeOpen -> ScopeCommitted, authorizes OnScopeCommit effects
; owned by act_scope, and creates at most one Obligation per intent.
(define-fun T_CommitScope () Bool
  (and (= (select scope_status act_scope) ScopeOpen)
       (= scope_status_p (store scope_status act_scope ScopeCommitted))
       (= eff_owner_p eff_owner)
       (= eff_mutation_p eff_mutation)
       (= eff_dispatch_p eff_dispatch)
       (forall ((e Int))
         (ite (and (= (select eff_owner e) act_scope)
                   (is_pre_release (select eff_phase e))
                   (= (select eff_dispatch e) OnScopeCommit))
              (and (= (select eff_phase_p e) EffReleaseAuthorized)
                   (ite (select obl_exists e)
                        (and (= (select obl_count_p e) (select obl_count e))
                             (= (select obl_exists_p e) true))
                        (and (= (select obl_count_p e) (+ (select obl_count e) 1))
                             (= (select obl_exists_p e) true))))
              (and (= (select eff_phase_p e) (select eff_phase e))
                   (= (select obl_count_p e) (select obl_count e))
                   (= (select obl_exists_p e) (select obl_exists e)))))))

; T5: ExplicitRelease(act_eff)
; Only after owning scope is Committed.
(define-fun T_ExplicitRelease () Bool
  (and (is_pre_release (select eff_phase act_eff))
       (= (select eff_dispatch act_eff) Explicit)
       (= (select scope_status (select eff_owner act_eff)) ScopeCommitted)
       (= scope_status_p scope_status)
       (= eff_owner_p eff_owner)
       (= eff_phase_p (store eff_phase act_eff EffReleaseAuthorized))
       (= eff_mutation_p eff_mutation)
       (= eff_dispatch_p eff_dispatch)
       (ite (select obl_exists act_eff)
            (and (= obl_count_p obl_count)
                 (= obl_exists_p obl_exists))
            (and (= obl_count_p (store obl_count act_eff (+ (select obl_count act_eff) 1)))
                 (= obl_exists_p (store obl_exists act_eff true))))))

; T6: AbortScope(act_scope)
; Transitions ScopeOpen -> ScopeAborted, cancels pre-release effects, 0 obligations.
(define-fun T_AbortScope () Bool
  (and (= (select scope_status act_scope) ScopeOpen)
       (= scope_status_p (store scope_status act_scope ScopeAborted))
       (= eff_owner_p eff_owner)
       (= eff_mutation_p eff_mutation)
       (= eff_dispatch_p eff_dispatch)
       (= obl_count_p obl_count)
       (= obl_exists_p obl_exists)
       (forall ((e Int))
         (ite (and (= (select eff_owner e) act_scope)
                   (is_pre_release (select eff_phase e)))
              (= (select eff_phase_p e) EffCancelledBeforeRelease)
              (= (select eff_phase_p e) (select eff_phase e))))))

; T7: StartDispatch(act_eff)
(define-fun T_StartDispatch () Bool
  (and (= (select eff_phase act_eff) EffReleaseAuthorized)
       (= scope_status_p scope_status)
       (= eff_owner_p eff_owner)
       (= eff_phase_p (store eff_phase act_eff EffDispatchStarted))
       (= eff_mutation_p eff_mutation)
       (= eff_dispatch_p eff_dispatch)
       (= obl_count_p obl_count)
       (= obl_exists_p obl_exists)))

; T8: ObserveOutcome(act_eff) -> Applied | NotApplied | Unknown
(define-fun T_ObserveOutcome () Bool
  (and (= (select eff_phase act_eff) EffDispatchStarted)
       (= scope_status_p scope_status)
       (= eff_owner_p eff_owner)
       (or (= eff_phase_p (store eff_phase act_eff EffApplied))
           (= eff_phase_p (store eff_phase act_eff EffNotApplied))
           (= eff_phase_p (store eff_phase act_eff EffUnknown)))
       (= eff_mutation_p eff_mutation)
       (= eff_dispatch_p eff_dispatch)
       (= obl_count_p obl_count)
       (= obl_exists_p obl_exists)))

; T9: ReconcileUnknown(act_eff) -> Applied | NotApplied (never creates a new obligation)
(define-fun T_ReconcileUnknown () Bool
  (and (= (select eff_phase act_eff) EffUnknown)
       (= scope_status_p scope_status)
       (= eff_owner_p eff_owner)
       (or (= eff_phase_p (store eff_phase act_eff EffApplied))
           (= eff_phase_p (store eff_phase act_eff EffNotApplied)))
       (= eff_mutation_p eff_mutation)
       (= eff_dispatch_p eff_dispatch)
       (= obl_count_p obl_count)
       (= obl_exists_p obl_exists)))

; T10: IdempotentRetry (stutter)
(define-fun Step () Bool
  (or T_OpenScope
      T_ProposeEffect
      T_AuthorizeEagerObservation
      T_CommitScope
      T_ExplicitRelease
      T_AbortScope
      T_StartDispatch
      T_ObserveOutcome
      T_ReconcileUnknown
      FrameUnchanged))

; --- Proof Obligations -------------------------------------------------------

; 1a. Base case: Init => FullInv (includes NoUncommittedMutationDispatch & AtMostOnceObligationPerIntent)
(echo "OBLIGATION effect_laws::base_case EXPECT unsat")
(push)
(assert Init)
(assert (not (FullInv scope_status eff_owner eff_phase eff_mutation eff_dispatch obl_count obl_exists)))
(check-sat)
(pop)

; 1b. Inductive step: FullInv /\ Step => NoUncommittedMutationDispatch'
(echo "OBLIGATION effect_laws::NoUncommittedMutationDispatch_inductive EXPECT unsat")
(push)
(assert (FullInv scope_status eff_owner eff_phase eff_mutation eff_dispatch obl_count obl_exists))
(assert Step)
(assert (not (NoUncommittedMutationDispatch scope_status_p eff_owner_p eff_phase_p eff_mutation_p eff_dispatch_p)))
(check-sat)
(pop)

; 2. Inductive step: FullInv /\ Step => AtMostOnceObligationPerIntent'
(echo "OBLIGATION effect_laws::AtMostOnceObligationPerIntent_inductive EXPECT unsat")
(push)
(assert (FullInv scope_status eff_owner eff_phase eff_mutation eff_dispatch obl_count obl_exists))
(assert Step)
(assert (not (AtMostOnceObligationPerIntent obl_count_p obl_exists_p)))
(check-sat)
(pop)

; 3. Full inductive closure: FullInv /\ Step => FullInv'
(echo "OBLIGATION effect_laws::full_inductive_closure EXPECT unsat")
(push)
(assert (FullInv scope_status eff_owner eff_phase eff_mutation eff_dispatch obl_count obl_exists))
(assert Step)
(assert (not (FullInv scope_status_p eff_owner_p eff_phase_p eff_mutation_p eff_dispatch_p obl_count_p obl_exists_p)))
(check-sat)
(pop)
