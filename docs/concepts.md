# Core Concepts

**Status:** informative explanation of the `implemented` semantic kernel, `partial` durable/virtual/evolution single-domain candidate, and `implemented` culmination/manifest layer. Where this explanation and the normative rules ever differ, the [Semantic specification](specification.md) and live schemas win.

This page explains how Telic's pieces fit together before you dive into the normative specification or wire schemas.

## 1. The public model: Flow, Run, Result

Telic keeps the authoring surface intentionally small:

```text
Flow -> Run -> Result

Inside a Flow:  call | wait | effect | scope
Outside a Run:  observe | decide | change
```

- A **Flow** is the program you author in Rust, TypeScript, Python, Go, or a declarative `telic.yaml` manifest. Before execution, the Rust kernel validates every schema and structural rule and seals the Flow into an immutable, content-addressed **`SealedPlan`** with a `PlanId` (`sha256:...`).
- A **Run** is one identified execution of a `SealedPlan` against a typed input Artifact.
- A **Result** is the Run's terminal outcome: a validated output Artifact, a declared failure, or cancellation — tracked independently from whether external world effects have finished settling.

Inside a Flow, every operation falls into one of four semantic kinds (plus `invoke` to call another named definition in the same immutable Plan):

| Operation | Semantic role | Failure and retry behavior |
| --- | --- | --- |
| `call` | Repeatable computation (model call, transform, scoring, lookup). | Records its semantic occurrence and provider Attempt before invocation. If the response is lost before checkpoint, a later Attempt may run again; never use `call` for non-repeatable world mutations. |
| `wait` | Durable suspension for an external signal, logical timer, or typed input. | Yields execution until an identified `WaitActivation` commits in CAS and reopens the Run. |
| `effect` | An identified external observation or world mutation with a declared `EffectProfile`. | Carries a structural `intent_id` and an explicit policy for dispatch timing and ambiguity. A lost response after dispatch becomes `unknown` and is settled through reconciliation, never silently resent as a new intent. |
| `scope` | Lexical boundary grouping decisions, effect release, and optional verification. | Controls when `on_scope_commit` effects release, and may attach a pure `criterion` plus bounded `convergence` (`1..=32` attempts). |

## 2. Canonical truth vs. rebuildable projections

Telic separates **canonical authority** from **derived views**:

- **Canonical truth** consists exclusively of admitted `SealedPlan`s, immutable `ArtifactRecord`s, complete ordered command batches, command receipts, admissions, and causal `Event`s.
- **Rebuildable projections** include Run status views, parked-wait indexes, scheduler frontiers, graphs, and observability spans. Replaying the canonical history with its exact Plans and Artifacts reproduces the same projection and `projection_digest`.

Because replay requires the exact Artifacts that produced past state, Telic tracks **`ReplayAvailability`** honestly. If required Artifacts were deleted or never retained, replay availability is downgraded rather than silently re-running providers to fabricate missing history.

## 3. Versioned Effectful Continuation (VEC) and execution fences

At runtime, Telic's central durable object is a **Versioned Effectful Continuation (VEC)**: durable execution state carrying the exact `PlanId`, lexical frame and scope stack, pending waits, epoch, execution fence, and at most one active driver claim.

```mermaid
flowchart TB
    ready["Ready Continuation<br/>no active driver claim"]
    claim["Acquire Claim CAS<br/>issued Clock ref + owner + TTL + fence+1"]
    running["Running Continuation<br/>fenced Attempt active"]
    wait["Waiting / Suspended<br/>parked on signal, timer, or input"]
    takeover["Explicit Takeover CAS<br/>expiry proved by new Clock head + old fence"]
    done["Terminal Run<br/>Completed / Failed / Cancelled"]

    ready --> claim --> running
    running -->|"wait"| wait
    wait -->|"WaitActivation CAS"| ready
    running -->|"stale worker finishes late"| running
    running -->|"lease expired -> explicit takeover"| takeover --> running
    running -->|"all work done & effects settled"| done
```

Two rules protect correctness across crashes and slow workers:

1. **Identity is structural, not operational.** Invocation, scope, wait, Effect, and occurrence IDs are derived from the admitted Plan and structural position — never from worker IDs, execution epochs, claim fences, or provider revisions.
2. **Ownership is fenced by an explicit epoch.** Every Running Continuation requires one active execution claim backed by an issued logical Clock observation. Expiry alone never mutates state; another worker must execute an explicit expiry-proven `takeover` pinned to the old fence. Late output from a superseded worker is rejected before it can commit.

## 4. Honest external effects and reconciliation

A network timeout after dispatching an HTTP POST, payment, or Git push cannot tell you whether the remote system applied the change. Ordinary retry loops guess — and risk duplicate mutations.

Telic models every external effect with a five-part **`EffectProfile`**:

- **`mutation`**: `observational` or `mutating`
- **`dispatch`**: `eager` (allowed only for observational effects while a scope is open), `on_scope_commit` (held until the owning scope commits), or `explicit` (prepared and held until an explicit caller `release` after commit)
- **`reconciliation`**: `queryable`, `externally_attested`, `human`, or `impossible`
- **`keyed_idempotency`**: whether the provider accepts `intent_id` as an idempotency key
- **`irreversible`**: whether the world change cannot be undone

```mermaid
flowchart TB
    staged["Admitted / Prepared<br/>pre-release"]
    cancelled["CancelledBeforeRelease<br/>NotApplied · 0 obligations"]
    auth["ReleaseAuthorized<br/>scope committed (and released if explicit)"]
    disp["DispatchStarted<br/>provider attempt pinned"]
    applied["Applied<br/>settled with effect-result/1"]
    not_app["NotApplied<br/>provider-confirmed"]
    unknown["Unknown<br/>response lost / ambiguous"]
    reconcile["Reconcile<br/>same intent_id + original binding"]

    staged -->|"scope aborts / run cancels"| cancelled
    staged -->|"scope commits"| auth --> disp
    disp -->|"confirmed applied"| applied
    disp -->|"confirmed not applied"| not_app
    disp -->|"timeout / crash / ambiguous"| unknown
    unknown --> reconcile
    reconcile -->|"ResolvedApplied"| applied
    reconcile -->|"ResolvedNotApplied"| not_app
    reconcile -->|"StillUnknown"| unknown
```

Notice that **Run execution** (`Active`, `Completed`, `Failed`, `Cancelled`) and **world settlement** are distinct axes:

- A Run cannot enter `Completed` while any Effect (even an observational one) remains unsettled.
- Failing or cancelling a Run cancels only waits and pre-release Effects (`CancelledBeforeRelease`). Any Effect that already began dispatch remains `Unknown` and can be settled only through explicit `Reconcile` using the original `intent_id` and pinned execution binding.

## 5. Plans vs. execution bindings

Canonical Plans describe **meaning and contracts** — never provider names, URLs, credentials, file paths, or deployment topology. Concrete realizations live in an immutable **`ExecutionBinding`** outside `PlanId`:

- Changing a provider's internal implementation or swapping SQLite for a directory store does **not** change `PlanId`.
- Changing a step, contract schema, or effect profile **does** change `PlanId`.
- Every persisted occurrence pins the exact `ExecutionBinding` that ran it. Updating future defaults never reinterprets historical work, and reconciling an `Unknown` effect always replays against the original binding.

## 6. Scope culmination and bounded convergence

Telic makes verified goal attainment a kernel law rather than an ad-hoc prompt loop:

```mermaid
flowchart TB
    body["Scope.body (Attempt k)<br/>proposes candidate & stages on_scope_commit effects"]
    crit["Scope.criterion (Pure, Read-only)<br/>disjoint provider when independent_binding = true"]
    sat["Satisfied<br/>admit CulminationWitness -> CommitScope -> release effects"]
    viol["Violated / Inconclusive<br/>AbortScope -> 0 obligations, cancel staged effects"]
    next["Attempt k + 1 <= max_attempts (1..=32)<br/>receives prior_verdicts via context_bind"]
    unconv["CulminationUnconverged<br/>Run fails safely with 0 released mutations"]

    body --> crit
    crit -->|"Satisfied"| sat
    crit -->|"Violated / Inconclusive"| viol
    viol -->|"k < max_attempts"| next --> body
    viol -->|"k == max_attempts"| unconv
```

- **Pure criterion**: Static sealing verifies that `Scope.criterion` cannot transitively invoke mutating effects, waits, or nested criterion scopes.
- **Self-proving `CulminationWitness`**: A criterion-guarded scope can commit only with an admitted witness whose `verdict_value` is `Satisfied`, SHA-256 bound to the verdict Artifact, and matched to `(run_id, plan_id, scope_id, scope_attempt)`.
- **Independent binding**: When `independent_binding: true`, static sealing rejects shared operations and runtime witness admission requires `body_providers` and `criterion_providers` (and their implementation IDs) to be strictly disjoint.
- **Zero-residue abort**: Aborting an attempt cancels all pre-release effects with zero `Obligation` records and feeds structured `VerdictFingerprint` counterexamples into the next attempt via `convergence.context_bind`.

See [Culmination and `telic.yaml`](culmination-and-manifest.md), [Oracle verification and calibration](oracle-and-calibration.md), and [Formal verification](formal-verification.md) for the full mechanics and Z3 proofs.

## 7. Durable storage, large virtual work, and live evolution

Beyond single-Run durability, Telic's single-domain candidate composes three higher capabilities over the same authenticated `StateRoot` CAS boundary:

- **Authenticated `StateRoot` storage**: Instead of cloning and hashing whole state on every write, `telic-durable` moves one small CAS head over persistent authenticated maps and logs. Reopen verifies only the small head and fixed manifest, loading bounded exact-key neighborhoods on demand.
- **Large virtual work**: Bounded materialized frontiers, opaque source cursors, weighted-deficit fairness, priority aging, capacity-slot leases, opaque cursor split/merge migration, and certified cold archiving with Merkle-verified selective rehydration.
- **Live evolution (`latest_compatible`)**: Reusable definitions can link against the newest compatible revision for **future** work while existing Runs and occurrences stay pinned to the exact Plan that started them. A revision that widens required components, effects, waits, capabilities, or authority is blocked from automatic takeover. State migration across Plan versions requires an exact-domain quiescence proof derived from the pinned `StateRoot`.

## 8. What stays outside the kernel

Telic stays intentionally small by keeping application and infrastructure concerns in replaceable plugins:

- **Agent Loops, Sessions, and model/tool protocols (ACP, MCP, A2A)** are not kernel semantics. The optional [`plugins/agent-interaction`](../plugins/agent-interaction/README.md) and [`plugins/agent-mcp`](../plugins/agent-mcp/README.md) packages lower Sessions, streams, and MCP tools onto generic Telic waits, effects, resources, and profile reducers.
- **Databases, object stores, HTTP servers, timers, and telemetry** sit behind explicit plugin crates documented in [Official plugins](plugins.md).
- **Distributed consensus / replica failover** and **untrusted-code sandboxing** are separate `proposed` profiles — not claims of the current single-domain candidate.

## Where to read next

- Look up exact normative terms in the [Glossary](glossary.md).
- Follow an executable walkthrough in [Hello World](../examples/hello-world/README.md) or [Durable evaluation campaign](../examples/durable-evaluation-campaign/README.md).
- Integrate from Rust, TypeScript, Python, or Go in [SDKs and multi-language integration](sdks.md).
- Dive into exact normative rules in the [Semantic specification](specification.md).
