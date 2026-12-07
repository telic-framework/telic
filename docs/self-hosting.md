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

```mermaid
flowchart TB
    scope["Operation::Scope<br/>convergence: max_attempts &lt;= 32 · independent_binding: true"]
    body["Scope.body (Generator: coding-agent / worktree-agent)<br/>1. Read task & prior_verdicts via context_bind<br/>2. Stage candidate patch in isolated worktree<br/>3. Stage on_scope_commit publish effect (HELD pre-release)"]
    crit["Scope.criterion (Independent Verifier: oracle-runner)<br/>Pure read-only gate:<br/>1. Z3 SMT proofs + negative calibration (scripts/verify-formal.py)<br/>2. Version-domain closure + refinement tests / ./verify.sh<br/>3. Emit closed CriterionVerdict (Satisfied | Violated | Inconclusive)"]
    gate{"Kernel Admission Gate<br/>(telic-core::Machine)"}
    abort["Violated / Inconclusive -> AbortScope<br/>0 obligations · staged publish cancelled<br/>Feed VerdictFingerprint to Attempt k + 1"]
    commit["Satisfied + disjoint providers -> CommitScope<br/>Admit CulminationWitness<br/>Authorize on_scope_commit publish effect once"]

    scope --> body --> crit --> gate
    gate -->|"Violated / Inconclusive"| abort -->|"k &lt; max_attempts"| body
    gate -->|"Satisfied"| commit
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
