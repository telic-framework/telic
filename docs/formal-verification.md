# Formal Verification

**Status:** implemented (Z3 SMT-LIB2 inductive proofs in [`formal/smt/`](../formal/README.md), runner in [`scripts/verify-formal.py`](../scripts/verify-formal.py), and executable bisimulation refinement in [`crates/telic-core/tests/formal_refinement.rs`](../crates/telic-core/tests/formal_refinement.rs)).

Telic's semantic kernel is deliberately small and pure so its highest-risk
safety invariants can be machine-checked by an SMT solver and bridged directly
to the Rust implementation via lockstep bisimulation testing.

## Two-Layer Verification Architecture

```mermaid
flowchart LR
    smt["SMT-LIB2 Inductive Model<br/>formal/smt/*.smt2"]
    z3["Z3 Solver (scripts/verify-formal.py)<br/>7 Safety Theorems (unsat)<br/>+ 1 Negative Calibration (sat)"]
    rust["Rust Semantic Kernel<br/>crates/telic-core::Machine"]
    bisim["Executable Bisimulation<br/>formal_refinement.rs<br/>AbstractSpec &lt;==&gt; Machine<br/>+ verify_replay() + root_parts"]

    smt --> z3
    rust --> bisim
    z3 -.->|"identical transition guards"| bisim
```

1. **Inductive SMT-LIB2 proofs** verify universal safety properties across
   unbounded scope attempts, effect intents, and acyclic definition graphs.
   For each dynamic property, Z3 discharges both:
   - **Base case:** `Init /\ (not Inv)` is `unsat`.
   - **Inductive step:** `Inv /\ Step /\ (not Inv')` is `unsat`.
   - **Full inductive closure:** the conjunction of all invariants is
     self-inductive across every allowed transition.
2. **Executable bisimulation refinement** prevents drift between the formal
   model and the real Rust kernel by running a minimal `AbstractSpec` mirror
   in lockstep with `telic_core::Machine`.

## Proved Theorems

### Effect Laws (`formal/smt/effect_laws.smt2`)

1. **`NoUncommittedMutationDispatch`** — No mutating `on_scope_commit` effect
   can enter `ReleaseAuthorized`, `DispatchStarted`, or `Applied` while its
   owning Scope is `Open` or `ClosedAborted`.
2. **`AtMostOnceObligationPerIntent`** — Every effect intent creates at most
   one `Obligation` across all transitions, retries, and reconciliations.

### Culmination & Convergence Laws (`formal/smt/culmination_laws.smt2`)

3. **`WitnessSoundness`** — A criterion-guarded Scope
   (`requires_witness == true`) can transition to `ClosedCommitted` only with a
   verified `CulminationWitness` whose `verdict_value` is `Satisfied` and whose
   `(run, plan, scope, attempt)` tuple matches the target Scope.
4. **`AbortedAttemptZeroObligations`** — Every `ClosedAborted` Scope attempt
   produces zero `Obligation` records and terminalizes all its pre-release
   Effects to `CancelledBeforeRelease`.
5. **`MonotonicAttemptProgression`** — `scope_attempt` is strictly bounded in
   `1..=max_attempts` (`<= 32`), and attempt `k > 1` can open only after
   attempt `k - 1` is `ClosedAborted`.
6. **`CriterionPurity`** — Proved by induction on invocation depth `n >= 0`: no
   `Mutating` effect, `Wait`, or nested `criterion` scope is reachable from any
   `Scope.criterion` definition in a sealed Plan.
7. **`IndependentBindingDisjointness`** — When `independent_binding == true`,
   the `provider_id` and `implementation_id` sets of `Scope.body` and
   `Scope.criterion` are strictly disjoint.

## Self-Calibration Negative Check

Formal proofs can become vacuous if preconditions are accidentally
contradictory. To guard against vacuity,
[`formal/smt/calibration_negative.smt2`](../formal/smt/calibration_negative.smt2)
takes the exact `WitnessSoundness` encoding from `culmination_laws.smt2` and
intentionally drops the witness guard on `CommitScope`.

`scripts/verify-formal.py` asserts that Z3 returns **`sat`** (a concrete
counterexample where a criterion-guarded scope commits without a valid
`Satisfied` witness), confirming the transition relation is satisfiable and
sensitive to real specification defects.

## Executable Refinement Bridge (`formal_refinement.rs`)

[`crates/telic-core/tests/formal_refinement.rs`](../crates/telic-core/tests/formal_refinement.rs)
implements `AbstractSpec` mirroring every guard in
`formal/smt/{effect_laws,culmination_laws}.smt2` and proves commuting-diagram
bisimulation against `telic_core::Machine`:

- **Multi-attempt convergence & reconciliation trace:** opens Attempt 1, stages
  and prepares a mutating `on_scope_commit` effect, verifies both models reject
  premature release/dispatch, witnessless commit, `Violated` witness commit,
  and overlapping-provider commit; aborts Attempt 1 (cancelling the effect to
  `CancelledBeforeRelease`/`NotApplied` with 0 obligations); opens Attempt 2,
  commits with a valid `Satisfied` witness (creating 1 obligation), authorizes
  release, dispatches, observes `Unknown`, and reconciles `ResolvedApplied`
  while obligation count remains 1.
- **Replay & pinned root-parts equivalence:** asserts `Machine::verify_replay()`
  and round-trips `Machine::snapshot()` -> `MachineSnapshot::root_parts()` ->
  `MachineSnapshot::from_root_parts()` -> `Machine::restore()`, checking
  identical `authority_root()` and `projection_root()` plus bisimulation on the
  restored Machine.
- **Negative transition parity:** verifies that both `AbstractSpec` and
  `Machine` reject the exact same illegal transitions (early attempt 2,
  attempt 2 while attempt 1 is open or committed, wrong-scope witness,
  double-commit, and attempt `> max_attempts`).

## Running Verification

```sh
# 1. Z3 inductive proofs + negative calibration check (13 obligations)
python3 scripts/verify-formal.py

# 2. Rust bisimulation refinement tests
cargo test -p telic-core --test formal_refinement

# 3. Kernel culmination static & dynamic law tests
cargo test -p telic-core --test culmination_laws
```

`scripts/verify-formal.py` automatically searches `PATH`,
`/opt/homebrew/bin/z3`, `/home/linuxbrew/.linuxbrew/bin/z3`,
`/usr/local/bin/z3`, and `/usr/bin/z3`, exiting `0` only when every theorem
returns `unsat` and the calibration check returns `sat`.
