; =============================================================================
; Telic Semantic Kernel — Self-Calibration Negative Check (MUST return sat)
; =============================================================================
; Purpose:
;   Proves our SMT encoding is non-vacuous and catches real specification bugs.
;   We take the exact WitnessSoundness model from culmination_laws.smt2 and
;   intentionally DROP the witness guard on T_CommitScope. Z3 MUST find a
;   concrete counterexample (sat) showing a criterion-guarded Scope committing
;   without a valid Satisfied CulminationWitness.
; =============================================================================

(set-logic ALL)

(declare-datatypes ((ScopeStatus 0)) (
  ((ScopeAbsent) (ScopeOpen) (ScopeCommitted) (ScopeAborted))
))

(declare-datatypes ((VerdictKind 0)) (
  ((VerdictNone) (VerdictSatisfied) (VerdictViolated) (VerdictInconclusive))
))

(declare-datatypes ((ScopeKey 0)) (
  ((MkScopeKey (sk_run Int) (sk_plan Int) (sk_attempt Int)))
))

(declare-const current_run Int)
(declare-const current_plan Int)

; Pre-state
(declare-const sc_status (Array Int ScopeStatus))
(declare-const sc_req_witness (Array Int Bool))
(declare-const sc_has_witness (Array Int Bool))
(declare-const sc_w_run (Array Int Int))
(declare-const sc_w_plan (Array Int Int))
(declare-const sc_w_scope (Array Int ScopeKey))
(declare-const sc_w_attempt (Array Int Int))
(declare-const sc_w_verdict (Array Int VerdictKind))

; Post-state
(declare-const sc_status_p (Array Int ScopeStatus))
(declare-const sc_req_witness_p (Array Int Bool))
(declare-const sc_has_witness_p (Array Int Bool))
(declare-const sc_w_run_p (Array Int Int))
(declare-const sc_w_plan_p (Array Int Int))
(declare-const sc_w_scope_p (Array Int ScopeKey))
(declare-const sc_w_attempt_p (Array Int Int))
(declare-const sc_w_verdict_p (Array Int VerdictKind))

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

(declare-const act_k Int)
(declare-const act_w_present Bool)
(declare-const act_w_run Int)
(declare-const act_w_plan Int)
(declare-const act_w_scope ScopeKey)
(declare-const act_w_attempt Int)
(declare-const act_w_verdict VerdictKind)

; INTENTIONALLY BUGGY CommitScope: omits the witness admission guard!
(define-fun BuggyCommitScope () Bool
  (and (= (select sc_status act_k) ScopeOpen)
       (= sc_status_p (store sc_status act_k ScopeCommitted))
       (= sc_req_witness_p sc_req_witness)
       (= sc_has_witness_p (store sc_has_witness act_k act_w_present))
       (= sc_w_run_p (store sc_w_run act_k act_w_run))
       (= sc_w_plan_p (store sc_w_plan act_k act_w_plan))
       (= sc_w_scope_p (store sc_w_scope act_k act_w_scope))
       (= sc_w_attempt_p (store sc_w_attempt act_k act_w_attempt))
       (= sc_w_verdict_p (store sc_w_verdict act_k act_w_verdict))))

(echo "OBLIGATION calibration_negative::dropped_witness_guard_counterexample EXPECT sat")
(push)
(assert (WitnessSoundness sc_status sc_req_witness sc_has_witness
                          sc_w_run sc_w_plan sc_w_scope sc_w_attempt sc_w_verdict))
(assert BuggyCommitScope)
(assert (not (WitnessSoundness sc_status_p sc_req_witness_p sc_has_witness_p
                               sc_w_run_p sc_w_plan_p sc_w_scope_p sc_w_attempt_p sc_w_verdict_p)))
(check-sat)
(pop)
