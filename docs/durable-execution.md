# Durable Execution and Crash Recovery

**Status:** `partial` (partial terminal candidate for one single-domain authority; source-implemented with focused fault and real process-death gates; final frozen-tree validation pending. Not a distributed consensus or multi-replica failover system).

This guide explains how Telic executes Runs across process restarts, expired workers, external waits, ambiguous effects, and bounded large virtual work over one authenticated `StateRoot` store.

## 1. End-to-end durable execution model

A durable Run never relies on an in-memory call stack or worker-local timer to stay consistent. Every state transition commits atomically through one small compare-and-swap (CAS) head over immutable authenticated map/log nodes (`telic.durable-state-root/1`):

```mermaid
flowchart TB
    caller["Caller / SDK (DurableEngine)"]
    clock["Logical Clock Authority<br/>telic-clock-system (SQLite)"]
    coord["Durable Runtime Coordinator<br/>(telic-durable)"]
    store[("DurableStore CAS Head<br/>SQLite WAL+FULL or DirectoryStore")]
    plugin["Pinned Provider Subprocess<br/>(telic.plugin/1)"]

    caller -->|"1. observe_clock(run_id)"| clock
    clock -->|"issued ClockObservationRef"| caller
    caller -->|"2. start / resume / takeover<br/>(owner + clock ref + TTL)"| coord
    coord -->|"3. Claim + Attempt CAS<br/>(non-blocking Clock guard held)"| store
    coord -->|"4. Call / DispatchEffect<br/>(pinned ExecutionBinding)"| plugin
    plugin -->|"5. Result / EffectResult / Lost ack"| coord
    coord -->|"6. Outcome + Continuation CAS"| store
```

### Narrow authority separation

Telic separates durable operations into three narrow Rust controls (mirrored by the exact targets each SDK sends over `telic.engine/1`):

| Control | Authority required | Permitted work |
| --- | --- | --- |
| `DurableStoreControl` | Store only | Bounded Run queries (`run_index_page`, `run_current`, child pages, `run_item`), `signal` / wait admission, `cancel`, Resource control, ordinary `evolve`, and explicit offline compaction/reclamation |
| `DurableProviderControl` | Store + admitted historical executor | Terminal `resolve_effect` for an already `Unknown` Effect (no Run claim or Clock needed) |
| `DurableRuntimeControl` | Store + admitted executor + issued current-head Clock | `start`, `resume`, `takeover`, `release`, plus Virtual and optional Agent controls |

## 2. Atomic Run creation (`StartRun`)

Starting a Run admits its exact `SealedPlan`, input Artifact, execution binding, `RunStarted` Event, initial `AttemptStarted` Event, Running Continuation, and execution claim in **one single CAS**:

- If the CAS acknowledgment is lost after commit, reopening and repeating the exact `StartRun` observes the retained Run rather than creating a duplicate or resetting progress.
- Reusing the same `run_id` with a different Plan or input fails closed as a semantic conflict before any provider I/O.
- Creating later Runs in the same durable domain preserves all existing Runs atomically.

## 3. Execution claims, logical Clock guards, and explicit takeover

Every Running Continuation carries at most one active execution claim backed by an issued logical Clock observation (`telic.clock-observation/1`):

```mermaid
sequenceDiagram
    participant W1 as Worker 1 (original)
    participant C as Clock Authority
    participant S as DurableStore CAS
    participant W2 as Worker 2 (replacement)

    W1->>C: observe_clock(run_id)
    C-->>W1: ClockRef(t=10)
    W1->>S: Start / Resume CAS (owner=W1, fence=1, expiry=t+TTL)
    S-->>W1: Committed (Running, fence=1)
    Note over W1: Worker 1 stalls or crashes past expiry
    W2->>C: observe_clock(run_id)
    C-->>W2: ClockRef(t=45 > expiry)
    W2->>S: Takeover CAS (expected_fence=1, new_owner=W2, fence=2)
    S-->>W2: Committed (Running, fence=2)
    W1--xS: Late checkpoint carrying fence=1
    Note over S: Rejected! Stale fence cannot mutate state
```

Key invariants enforced by the kernel and durable coordinator:

1. **No ambient wall clocks:** SDKs never read local system time or forge Clock receipts. A current-head Clock guard must enclose the final Store CAS for every claim, resume, takeover, or M3 lease transition.
2. **Expiry alone changes nothing:** Passing the logical TTL never silently cancels or reassigns work. Another worker must submit an explicit `takeover(run_id, expected_fence, new_claim)` proving expiry against a fresh current-head Clock.
3. **Only a freshly admitted Attempt permits provider I/O:** An existing Running Attempt returns `InFlight` (including after a lost CAS response) and must not invoke the provider a second time.
4. **Component Call vs. Effect honesty:** A committed component occurrence replays its recorded result without reinvocation. However, if a plain `call` returns from a provider and the process dies *before* the result/Continuation CAS commits, a later Attempt may run that component again. Anything that must not repeat belongs in a mutating `effect` with keyed idempotency and reconciliation.

## 4. Waits, signals, timers, and identified activations

When a Flow executes `wait`, the Continuation yields durably and parks on a Plan-declared source (`signal`, `timer`, or typed `input`):

- External transport lives behind `WaitSourceDriver` (official adapters: `telic-activation-http` for signals and `telic-activation-timer` for logical timers).
- Every delivery carries a stable **`activation_id`** (`telic.wait-activation/1`). The driver selects bounded targets from the rebuildable parked-wait index, commits the activation CAS, and acknowledges the transport **only after** the CAS commits.
- Redelivering the same `activation_id` returns the original `telic.wait-activation-receipt/1` idempotently; reusing an `activation_id` for different targets or values fails as a conflict.
- For `consume_once: true` signals, durable CAS decides at most one winner; already completed or cancelled targets in a broadcast become terminal nonwinners rather than blocking valid peers.
- Admitting an activation marks the Continuation `Ready` without implicitly running it. A subsequent `resume` advances the epoch and opens a new fenced Attempt.

## 5. Effect policies and ambiguity settlement

Effects inside durable scopes follow three closed dispatch policies:

| `dispatch` | Allowed `mutation` | When provider dispatch occurs |
| --- | --- | --- |
| `eager` | `observational` only | May dispatch and bind its settled Artifact while the owning scope is still `Open` |
| `on_scope_commit` | `observational` or `mutating` | Held in `Admitted`/`Prepared` until the owning scope commits (including passing `Scope.criterion` if present) |
| `explicit` | `observational` or `mutating` | Remains prepared after scope commit until a caller issues an idempotent `release(intent_id, claim)` |

If a process crashes or times out after `DispatchStarted` commits:

- The Effect transitions to `Unknown` in the same CAS as its outbox state.
- Reopening the domain keeps the entry reconciliation-eligible indefinitely — it is **never** automatically redispatched as a fresh intent.
- Settling it requires `resolve_effect` (`Reconcile`) carrying the original `intent_id`, `execution_binding`, `occurrence_binding`, `claim_owner`, and `claim_epoch` (and matching `telic.effect-provider-attempt/1`).
- Failing or cancelling a Run cancels only pending waits and pre-release Effects (`CancelledBeforeRelease`), while leaving already dispatched `Unknown` Effects reconcilable only through `Reconcile`.

## 6. Bounded queries and large virtual work

Ordinary durable operations never clone or scan the complete domain:

- **Seven bounded queries** (`run_index_page`, `run_current`, `run_wait_page`, `run_effect_page`, `run_occurrence_page`, `run_attempt_page`, `run_item`) require explicit item and canonical-byte budgets and return revision- and `StateRoot`-pinned responses. Run Wait pages read compact `DurableWaitSummary` leaves without loading or compiling full wait schemas.
- **Large virtual work** (Rust runtime `telic-durable` + `telic-virtual`) extends single-domain durability to bounded materialized frontiers over opaque source cursors, deterministic weighted-deficit fairness with priority aging, capacity-slot leases with explicit post-expiry recovery, verified cursor split/merge migrations, and cold archiving with Merkle-verified selective rehydration (currently reloading verified immutable manifests up to 8 MiB).

## Where to read next

- Walk through crash recovery and mid-run policy upgrades in [Durable evaluation campaign](../examples/durable-evaluation-campaign/README.md).
- Learn how Plans evolve safely across in-flight Runs in [Live evolution and safe upgrades](live-evolution.md).
- Configure SQLite, DirectoryStore, Clock persistence, and offline compaction in [Operations and single-domain setup](operations-and-deployment.md).
- Diagnose claim, conflict, or `Unknown` failures in [Troubleshooting and diagnostics](troubleshooting.md).
