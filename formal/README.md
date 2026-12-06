# Telic Formal Verification

**Status:** implemented (Z3 SMT-LIB2 inductive proofs + Rust bisimulation refinement gate).

This directory contains machine-checked SMT-LIB2 inductive proofs of the Telic
semantic kernel's core effect, culmination, and bounded-convergence laws,
paired with an executable refinement test in
[`crates/telic-core/tests/formal_refinement.rs`](../crates/telic-core/tests/formal_refinement.rs).

## Proof Architecture

Formal verification operates in two layers that close the gap between abstract
specification and live Rust implementation:

1. **Inductive SMT-LIB2 Safety Proofs (`formal/smt/*.smt2`)** — Universal
   inductive proofs over unbounded scope and effect-intent arrays, checked by
   Z3. Every safety invariant is proved by discharging both the base case
   (`Init => Inv`) and the inductive step (`Inv /\ Step => Inv'`) via `unsat`
   of the negated obligation.
2. **Executable Bisimulation Refinement (`formal_refinement.rs`)** — A minimal
   abstract state machine mirroring the exact transition guards of
   `formal/smt/{effect_laws,culmination_laws}.smt2` executes step-by-step in
   lockstep with `telic_core::Machine`, asserting commuting-diagram state
   equivalence, `Machine::verify_replay()`, pinned-reducer parity, and exact
   rejection agreement on illegal transitions.

## Proof Obligations

| File | Obligation | Expected | Property |
| --- | --- | --- | --- |
| `smt/effect_laws.smt2` | `NoUncommittedMutationDispatch` | `unsat` | No mutating `on_scope_commit` effect enters `ReleaseAuthorized`, `DispatchStarted`, or `Applied` while its owning Scope is `Open` or `ClosedAborted`. |
| `smt/effect_laws.smt2` | `AtMostOnceObligationPerIntent` | `unsat` | Every effect intent creates at most one `Obligation` across all transitions, retries, and reconciliations. |
| `smt/culmination_laws.smt2` | `WitnessSoundness` | `unsat` | A criterion-guarded Scope (`requires_witness == true`) transitions to `ClosedCommitted` only with a verified `CulminationWitness` whose `verdict_value` is `Satisfied` and whose `(run, plan, scope, attempt)` tuple matches the target Scope. |
| `smt/culmination_laws.smt2` | `AbortedAttemptZeroObligations` | `unsat` | Every `ClosedAborted` Scope attempt produces zero Obligations and terminalizes all its pre-release Effects to `CancelledBeforeRelease`. |
| `smt/culmination_laws.smt2` | `MonotonicAttemptProgression` | `unsat` | `scope_attempt` is bounded in `1..=max_attempts` (`<= 32`), and attempt `k > 1` opens only after attempt `k - 1` is `ClosedAborted`. |
| `smt/culmination_laws.smt2` | `CriterionPurity` | `unsat` | No `Mutating` effect, `Wait`, or nested `criterion` scope is reachable at any depth from any `Scope.criterion` definition in a sealed Plan. |
| `smt/culmination_laws.smt2` | `IndependentBindingDisjointness` | `unsat` | When `independent_binding == true`, the `provider_id` and `implementation_id` sets of `Scope.body` and `Scope.criterion` are strictly disjoint. |
| `smt/calibration_negative.smt2` | `dropped_witness_guard_counterexample` | `sat` | Self-calibration check: intentionally dropping the witness guard on `CommitScope` produces a concrete counterexample (`sat`), proving the SMT encoding is non-vacuous. |

## Running the Proofs

Run the SMT-LIB2 suite with Z3:

```sh
python3 scripts/verify-formal.py
```

The runner locates `z3` on `PATH` or standard Homebrew/Linuxbrew paths
(`/opt/homebrew/bin/z3`, `/home/linuxbrew/.linuxbrew/bin/z3`), runs every
`formal/smt/*.smt2` file, asserts every expected `unsat`/`sat` outcome, and
exits non-zero on any mismatch or solver error.

Run the executable refinement bridge:

```sh
cargo test -p telic-core --test formal_refinement
```

See [Formal Verification](../docs/formal-verification.md) for the complete
design and verification guide.
