# Glossary

**Status:** informative reference cross-checked against live Rust types, frozen JSON Schemas, and [`versioning/version-domains.json`](../versioning/version-domains.json). Normative definitions live in the [Semantic specification](specification.md).

## A

### Actor
Command provenance metadata identifying who submitted a command. An Actor is **not** authentication or capability authorization; host embeddings own policy enforcement.

### Apply Report (`telic.apply-report/1`)
The closed JSON report emitted by `telic apply` (`crates/telic-manifest`). Records `plan_id`, `run_id`, terminal `outcome` (`completed`, `calibration_failed`, `min_reach_failed`, `inconclusive`, or `failed`), `calibration_mutants_killed`, `calibration_mutants_survived`, `reached_states`, `attempts`, optional `witness`, optional `result`, and optional `error`. Defined in [`schemas/manifest.schema.json`](../schemas/manifest.schema.json).

### Artifact (`telic.artifact/1`)
An immutable, content-addressed value stored in canonical stores (`ArtifactRecord`) and referenced by an `ArtifactRef`. Typed JSON Artifacts pin an exact content-addressed `ArtifactTypeContract` kind; opaque byte Artifacts remain schema-free.

### Attempt
One concrete execution try of a Continuation or component occurrence, separated from semantic occurrence identity. Each Attempt carries a monotonically advancing execution fence so late output from a superseded Attempt cannot commit.

## C

### Calibration Mutant (`policy.calibration_mutants`)
A deliberately defective mutant identifier tested against an Oracle's reference candidate **before** `Scope.body` runs during `telic apply`. Every declared mutant must be killed by at least one Oracle law; any surviving mutant fails closed with `outcome: "calibration_failed"` and `attempts: 0`. See [Oracle verification and calibration](oracle-and-calibration.md).

### Canonical Truth
The minimal authoritative record from which all runtime state can be verified and replayed: admitted `SealedPlan`s, immutable Artifacts, complete ordered command batches, command receipts, admissions, and causal `Event`s. Indexes, schedulers, graphs, and UI views are rebuildable projections.

### Clock Observation (`telic.clock-observation/1`)
A content-identified, strictly monotonic per-scope logical time receipt issued by a Clock authority (such as `telic-clock-system`). Current-head Clock observations guard execution claims, takeovers, and M3 lease transitions; older receipts remain resolvable only for historical replay.

### Component (`call`)
An abstract, typed computation declared with `input_schema`, `output_schema`, and a required `output_artifact_kind` (for example `telic.component-output/1`). Component Calls carry no external exactly-once promise if a response is lost before checkpoint.

### Convergence Context (`telic.convergence-context/1`)
The immutable object `{ attempt, max_attempts, prior_verdicts }` optionally bound via `convergence.context_bind` inside a converging `Scope.body` so attempt `k > 1` can repair against exact counterexamples from prior attempts.

### Criterion Verdict (`telic.criterion-verdict/1`)
The closed tri-state verdict returned by a `Scope.criterion` definition (capped at 128 KiB canonical JSON, `MAX_VERDICT_BYTES`):
- `Satisfied { evidence }`
- `Violated { fingerprint, counterexample, diagnostics? }`
- `Inconclusive { code, reason }`

Defined in `crates/telic-core/src/model.rs`.

### Culmination Witness (`telic.culmination-witness/1`)
A self-proving Artifact required to commit any criterion-guarded `Scope`. Binds `(run_id, plan_id, scope_id, scope_attempt)`, the candidate `ArtifactRef`, the verdict `ArtifactRef`, the exact `Satisfied` `verdict_value` (SHA-256 checked against the verdict Artifact), `independent_binding`, and the concrete `body_providers` and `criterion_providers` sets.

## E

### Effect (`effect`)
An identified external observation or world mutation declared with an `EffectContract` and `EffectProfile` (`mutation`, `dispatch`, `reconciliation`, `keyed_idempotency`, `irreversible`). Structural identity is the content-addressed `intent_id` (`telic.effect-intent/1`). See [Specification §11](specification.md#11-effects).

### Effect Provider Attempt (`telic.effect-provider-attempt/1`)
The content-addressed attempt token (`attempt_version`, `attempt_id`, `claim_owner`, `claim_epoch`) passed on every `telic.plugin/1` `dispatch_effect` and `reconcile_effect` call and echoed back by the provider before settlement.

### Engine Protocol (`telic.engine/1`)
The sole CLI Engine stdin/stdout JSON RPC envelope. Every success echoes the complete inner `EngineRequest` strictly accepted by the decoder alongside its closed response; SDKs compare the echo structurally with the exact wire JSON sent before trusting the payload. Compact envelopes are bounded to 64 MiB request, 64 MiB success payload, 128 MiB + 32-byte framing complete response, and 1 MiB diagnostic stderr.

### Execution Binding (`telic.execution-binding/1`)
The immutable concrete realization pinned to an occurrence (provider IDs, implementation IDs, immutable revisions, runtime closure). Kept strictly outside `PlanId` so provider swaps do not change program meaning and historical occurrences retain exact provenance.

### Execution Fence
A monotonically advancing ownership epoch bound to an active Continuation claim or capacity-slot lease. Rejects late writes from stale workers after takeover or expiry recovery.

## F

### Flow
The high-level program authored via an SDK `FlowBuilder` or a `telic.yaml` manifest before canonical sealing.

### Frozen IR (`telic.ir/1`)
The language-neutral acyclic intermediate representation sealed by `telic-core`. All four language SDKs and `telic-manifest` compile to `telic.ir/1`.

## I

### Independent Binding (`independent_binding: true`)
A `ScopeCriterion` clause enforcing strict separation between generator and verifier: static sealing rejects shared operations between `Scope.body` and `Scope.criterion`, and runtime `CulminationWitness` admission requires strictly disjoint `provider_id` and `implementation_id` sets.

## L

### Latest Compatible (`latest_compatible`)
The default module-linking strategy in Live Evolution: new Plans link against the newest compatible leaf revision, blocking automatic takeover whenever a revision widens reachable components, effects, waits, capabilities, or authority. Never mutates existing Runs or historical Plans.

## M

### Manifest (`telic.manifest/1`)
The four-section declarative YAML/JSON authoring format (`imports`, `flow`, `bindings`, `policy`, plus `manifest_version` and `name`) compiled by `crates/telic-manifest` and executed with `telic apply`. Defined in [`schemas/manifest.schema.json`](../schemas/manifest.schema.json).

### `min_reach` (`policy.min_reach`)
A list of state tags declared in a manifest's `policy` section that must be observed at least once during Oracle verification. Prevents vacuous passes where a verifier never exercised key behaviors; missing tags produce `Inconclusive` (`min_reach_not_satisfied`) or `ApplyReport` outcome `min_reach_failed`.

## O

### Obligation (`telic.effect-obligation/1`)
An explicit world-settlement obligation transferred at most once per effect intent when its owning Scope commits (`AtMostOnceObligationPerIntent`). Aborted scopes create zero obligations.

### Occurrence
A structurally identified semantic instance of a component call, effect, or virtual work item within a Run and Plan. Distinct from concrete provider `Attempt`s.

### Oracle Driver (`OracleDriver`)
A deterministic specification verifier (`plugins/oracle-runner`, crate `telic-oracle`) pairing formal `OracleLaw`s with an independent reference model, `SplitMix64` seeded history generation, fingerprint-preserving delta shrinking, `min_reach` tracking, and `calibration_mutants` testing.

## P

### Package (`telic.package/1`)
A reusable declarative manifest exporting components, effects, definitions, and optional default providers (for example `telic/oracle@1.0.0` and `telic/coding-agent@1.0.0`), referenced from `telic.manifest/1` `imports` using SemVer selectors (`@1`, `@1.0`, `@1.0.0`).

### PlanId
The `sha256:...` content-addressed identity computed by `telic_core::seal_plan` over canonical RFC 8785 JSON bytes of a validated `PlanCandidate`.

### Plugin Protocol (`telic.plugin/1`)
The process-plugin JSON protocol spoken over stdin/stdout (bounded to 8 MiB per message) between the runtime and external providers (`Describe`, `Call`, `PrepareEffect`, `DispatchEffect`, `ReconcileEffect`). Defined in [`schemas/plugin-protocol.schema.json`](../schemas/plugin-protocol.schema.json).

## R

### Reconciliation (`Reconcile`)
The explicit process of settling an `Unknown` effect using its original `intent_id`, arguments, `telic.effect-provider-attempt/1`, and pinned execution binding into `ResolvedApplied`, `ResolvedNotApplied`, or `StillUnknown`.

### Replay Availability (`ReplayAvailability`)
An explicit classification reporting whether a Run's retained Plans and Artifacts are complete enough for exact state replay. Missing data degrades availability rather than fabricating state.

### Resource Handle (`telic.resource/1`)
A provider-neutral semantic descriptor for cross-Run values (inline text/JSON/bytes, external objects, directories, collections, snapshots, or public URLs). Excludes credentials, signed URLs, and replaceable locator sets from Resource identity.

## S

### Scope (`scope`)
A lexical region in `telic.ir/1` with auto-commit semantics that gates `on_scope_commit` effects and optionally carries `criterion` and bounded `convergence` (`1..=32` attempts).

### Sealed Plan (`SealedPlan`)
An immutable, schema-validated, canonicalized `telic.ir/1` Plan paired with its `PlanId`.

### StateRoot (`telic.durable-state-root/1`)
The fixed content-addressed manifest rooted by a `DurableStore`'s small CAS head, indexing Core authority and closed profile families via persistent authenticated maps and logs.

### Status Ladder
Telic's strict evidence hierarchy distinguishing `source-implemented`, `partial terminal candidate; validation pending`, `released/published`, `operator-migrated`, and `deployed`. Defined in [Conformance and status](conformance.md#status-ladder).

## V

### Verdict Fingerprint (`VerdictFingerprint`)
A stable three-tuple `{ law, checkpoint, code }` (each 1..=256 printable Unicode scalars) identifying a specific `CriterionVerdict::Violated` cause. Preserved verbatim across Oracle delta shrinking so shrinking minimizes the history without drifting onto an unrelated bug.

### Version Domain
One exact versioned identity registered in [`versioning/version-domains.json`](../versioning/version-domains.json) (341 domains in the current tree), governing wire, semantic, persistence, binding, receipt, or projection formats under an exact-reject policy. See [Version contracts and compatibility](version-contracts.md).

### Versioned Effectful Continuation (VEC)
Telic's central durable runtime state object combining Plan identity, frame/scope stack, pending waits, epoch, execution fence, and at most one active driver claim.

## W

### Wait Activation (`telic.wait-activation/1`)
A durably identified external signal or timer delivery admitted through CAS to wake matching parked waits idempotently and decide consume-once winners without worker-timing races.

### World Outcome (`WorldOutcome`)
The settled external status of an Effect (`Applied`, `NotApplied`, or `Unknown`), tracked separately from Run execution status (`Active`, `Completed`, `Failed`, `Cancelled`).
