# Self-Hosting Telic

**Status:** implemented (declarative self-hosting workflows in `examples/self-hosting-telic/telic.yaml` and `examples/live-worktree-self-hosting/telic.yaml`, backed by `telic-core` culmination laws, `telic-manifest` subprocess & Git-worktree providers, `plugins/oracle-runner` `oracle.verify_command`, and `scripts/verify-formal.py`).

Self-hosting demonstrates Telic's core thesis in the strongest possible setting:
using Telic's own bounded-convergence scopes, deferred mutation gating,
independent criterion bindings, and formal verification gates to propose,
verify, and publish changes to Telic itself.

## Architecture of the Self-Hosting Loop

The self-hosting workflow (`examples/self-hosting-telic/telic.yaml`) is authored
as an ordinary `telic.manifest/1` file importing the standard Coding Agent and
Oracle packages — it uses zero special-case kernel hooks.

```text
Operation::Scope (convergence: max_attempts <= 32, independent_binding: true)
  |
  +-- Scope.body (Generator Provider: coding-agent)
  |     1. Inspect task & prior_verdicts (via convergence context_bind)
  |     2. Propose candidate kernel / protocol patch
  |     3. Stage `on_scope_commit` mutating effect: publish / apply patch
  |        (HELD pre-release — cannot dispatch while Scope is Open)
  |
  +-- Scope.criterion (Independent Verifier Provider: oracle-runner)
        Pure, read-only verification pipeline:
        1. Formal SMT gate: `python3 scripts/verify-formal.py` (all unsat + calibration sat)
        2. Version-domain closure: `python3 scripts/version_domains.py check`
        3. Refinement & kernel oracle: `cargo test -p telic-core --test formal_refinement`
                                       + `cargo test -p telic-core --test culmination_laws`
        4. Emit closed `CriterionVerdict` (`Satisfied` | `Violated` | `Inconclusive`)
  |
  +-- Kernel Admission Gate (`telic-core::Machine`)
        - Violated / Inconclusive -> AbortScope (0 obligations, staged publish cancelled),
          feed structured `VerdictFingerprint` + counterexample into Attempt k + 1.
        - Satisfied + disjoint providers -> Admit `CulminationWitness`, CommitScope,
          authorize `on_scope_commit` publish effect exactly once.
```

## Safety Guarantees for Self-Modification

Self-hosting inherits every kernel invariant without trusting the proposing
agent:

1. **No unverified patch publication (`NoUncommittedMutationDispatch`).**
   The `on_scope_commit` publish effect cannot enter `ReleaseAuthorized` or
   `DispatchStarted` until the owning Scope transitions to `ClosedCommitted`
   with a verified `Satisfied` `CulminationWitness`.
2. **Strict generator/verifier separation (`IndependentBindingDisjointness`).**
   With `independent_binding: true`, static sealing and runtime witness
   admission enforce that the coding agent (`Scope.body`) and the verification
   oracle (`Scope.criterion`) share neither operations, providers, nor
   implementations.
3. **Pure verification (`CriterionPurity`).**
   The criterion definition is statically barred from invoking mutating
   effects, durable waits, or nested criterion scopes, so verification cannot
   side-effect the repository or publish artifacts behind the scope's back.
4. **Zero-residue failed attempts (`AbortedAttemptZeroObligations`).**
   Every rejected patch attempt aborts cleanly with zero obligations and all
   staged publish intents terminalized to `CancelledBeforeRelease`.
5. **Bounded convergence (`MonotonicAttemptProgression`).**
   Attempts advance strictly monotonically up to `max_attempts <= 32`. If the
   generator cannot satisfy the formal, version-domain, and refinement gates
   within budget, the Run terminates cleanly with
   `RunFailureClass::CulminationUnconverged`.
6. **Non-vacuous formal gate.**
   Because `scripts/verify-formal.py` runs both the inductive proofs (`unsat`)
   and the negative self-calibration check (`sat`), a patch that weakens a
   formal invariant or breaks the SMT encoding fails the criterion before
   publication.

## Related Documents

- [Scope Culmination & `telic.manifest/1`](culmination-and-manifest.md) — Semantics of `convergence`, `criterion`, and `telic apply`.
- [Formal Verification](formal-verification.md) — SMT-LIB2 theorems and `formal_refinement.rs` bisimulation.
- [Testing](testing.md) — Running focused gates and full repository verification.
