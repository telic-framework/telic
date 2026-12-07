# Live Evolution and Safe Upgrades

**Status:** `partial` (partial terminal candidate for one provider-neutral durable domain; source-implemented across Rust, TypeScript, Python, and Go controls; final frozen-tree validation pending).

Long-running programs inevitably change while work is still in flight. Telic treats upgrades as **immutable, auditable graph transitions** so future work can advance cleanly while completed and active work keeps its exact historical meaning.

## 1. Core principle: `latest_compatible` is a link-time rule, never a mutable pointer

When a Plan template references a reusable subflow definition using `latest_compatible` (the default strategy):

```mermaid
flowchart TB
    pub["1. Publish new leaf revision<br/>(e.g., scorer v2)"]
    check{"2. Reachable no-widening check<br/>New components, effects, waits,<br/>capabilities, or authority?"}
    block["Blocked!<br/>Revision retained in history;<br/>prior head stays active"]
    link["3. Relink affected parent templates<br/>Seal new immutable PlanId (Plan v2)"]
    old["Existing Runs & completed occurrences<br/>Stay pinned to Plan v1 (immutable history)"]
    new["New Runs & future virtual claims<br/>Select Plan v2 via rollout/canary decision"]

    pub --> check
    check -->|"Yes (widens contract)"| block
    check -->|"No (compatible)"| link
    link --> old
    link --> new
```

1. **Complete acyclic dependency resolution:** Telic resolves the full module dependency closure and seals every selected revision into a new immutable `SealedPlan` with a distinct `PlanId`.
2. **Reachable no-widening admission:** Publishing a leaf revision automatically relinks future parent Plans **only** if it does not widen reachable components, effects, waits, capabilities, or authority requirements. Incompatible updates are recorded without silently advancing the active head.
3. **Immutable history:** Every existing Run and every persisted occurrence retains the exact `PlanId` and `ExecutionBinding` that started it. Replay never reinterprets past results under newer code.
4. **Explicit pinning:** Templates may pin one exact revision (`pinned`) instead of `latest_compatible` whenever automatic relinking is undesired.

## 2. Progressive delivery: shadow, canary, gates, and rollback

Telic owns the deterministic admission rules, immutable observations, and promotion/rollback decisions while keeping concrete metrics acquisition, deployment orchestration, and traffic routing behind replaceable plugins:

- **Shadow execution (`ShadowDriver`):** Evaluates candidate Plans against isolated shadow inputs and records immutable `ShadowComparison` evidence without mutating live Runs. Missing shadow inputs perform zero provider calls and zero CAS mutations.
- **Deterministic canary & rollout decisions:** Directs a deterministic share (`basis_points`) of **future** work to a target `PlanId` while preserving a known fallback `PlanId`. Every virtual claim commits its evolution selection, `OccurrencePin`, and capacity-slot lease in **one atomic CAS**.
- **Observation gates & rollback:** Immutable `RolloutObservation` records feed deterministic `RolloutGate` evaluations that promote or roll back to the last authoritative fallback.

## 3. Moving active state across Plan versions

When an in-flight Run must move from `Plan v1` to `Plan v2` rather than simply draining under `Plan v1`, Telic supports two explicit, fail-closed paths:

### Option A: Quiescence-gated safe-point migration

1. The caller submits exact source Run, Plan, and epoch intent (caller-authored safe-point booleans are rejected).
2. The durable coordinator derives a content-addressed quiescence proof from one pinned `StateRoot`: the Continuation must be `Ready`, root-scoped, and framed, with **zero** pending waits, pending/claimed/unknown outbox entries, nonterminal Effects, unresolved blocking obligations, active Attempts, active effect-dispatch claim leases, or open nested scopes.
3. Only after that proof matches durable authority does Telic invoke the pinned `MigrationAdapter` plugin (`telic.evolution-plugin/1`, bounded to 16 MiB) to produce the transformed state Artifact and preservation evidence.
4. The final CAS consumes that exact-head receipt and replaces the Continuation as a claim-free `Ready` safe point under the target Plan. Normal `resume` separately acquires the next execution claim.

### Option B: Explicit replacement Run (`restart_under_new_plan`)

Instead of transforming old state in place, an explicit `restart_under_new_plan` authorization records durable authority to start a distinct replacement Run under an exact target `PlanId`, leaving the old Run's history intact and uninterpreted.

## 4. Cross-language control via `telic.live-evolution-control/1`

All four official SDKs (Rust, TypeScript, Python, Go) expose the exact same template-scoped `DurableEngine.evolve(command)` boundary over `telic.engine/1` (`execute_live_evolution`):

- **Zero client-side sequencing:** SDKs construct closed `LiveEvolutionCommand` envelopes; the Rust controller resolves dependencies, checks compatibility, invokes pinned migration/shadow subprocesses when required, and commits all normalized StateRoot families in one CAS.
- **Narrow provider attachment:** Ordinary registry, relink, rollout, observation, gate, pin, and restart operations send **Store only** (neither migration nor shadow process targets). Migration sends only the pinned migration target; shadow sends only the pinned shadow target.
- **Exact `EvolutionCommit` receipt:** Every successful mutation returns `{ observed_revision, committed_revision, receipt }`. After matching the outer `telic.engine/1` request echo, each SDK verifies the receipt against the exact `evolution_id` and complete submitted command. Replaying an identical `command_id` returns the original outcome without repeating provider I/O; reusing an ID for different work fails before any plugin call.

## 5. Observe it live in 30 seconds

Run the credential-free evaluation campaign tour to watch crash recovery, a compatible mid-run scorer upgrade (`strict` -> `weighted`), and a blocked incompatible update:

```sh
cargo run -p telic-example-durable-evaluation-campaign -- demo
```

## Where to read next

- Follow step-by-step `evolve` commands in [Durable evaluation campaign](../examples/durable-evaluation-campaign/README.md).
- Read the normative rules in [Semantic specification §12.1](specification.md#121-semantic-plan-evolution).
- Check cross-language SDK controls in [SDKs and multi-language integration](sdks.md).
- See exact wire limits and failure classifications in [Troubleshooting and diagnostics](troubleshooting.md).
