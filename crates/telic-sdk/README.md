# Telic for Rust

`telic` is the Rust authoring and engine-client facade for the Telic semantic
execution framework. It emits the same frozen IR and control records as the
TypeScript, Python, and Go SDKs; semantic identity, admission, reduction, and
replay remain owned by the Rust engine.

Until the next public release is finalized, consume the SDK from the same
reviewed source checkout as the Engine:

```toml
[dependencies]
telic = { path = "../telic/crates/telic-sdk" }
```

The previously published `0.2.0` packages predate the current breaking Engine,
durable receipt, process-target, and archive contracts and are not compatible
with this source generation.

Build a provider-neutral Flow:

```rust
use telic::{Expression, FlowBuilder, PlanCandidate};

fn hello_flow() -> PlanCandidate {
    FlowBuilder::new(
        "hello",
        serde_json::json!({"type": "object"}),
        serde_json::json!({"type": "object"}),
    )
    .finish(Expression::Input)
}
```

Add `serde_json` when using the `json!` convenience macro. A Flow declares
abstract components, effects, waits, and scopes; concrete models, tools,
storage, queues, sandboxes, and Agent Loops remain replaceable plugins or
application code. Every component declaration supplies its required Plan-owned
output Artifact kind. Ordinary components pass
`telic::COMPONENT_OUTPUT_ARTIFACT_KIND`; Resource-producing components
pass the exact `telic.typed-json/sha256-...` kind derived by
`framework_artifact_contract(ResourceHandle).typed_artifact_kind()`. The
logical Resource framework type key is not a persisted output kind, and there
is no default. The Engine validates each returned value against that
component's output schema before canonical JSON is stored under the declared
kind.

Build the matching CLI from that checkout:

```sh
cargo build -p telic-cli
```

Build an `EnginePluginTarget` with an explicit `EngineProcessConfig`, then pass
that complete target to `DurableEngine::new("telic", store, executor, clock)`.
The target fixes arguments, an ambient-cleared environment, optional working
directory, runtime closure, timeout, and byte limits; provider-owned ledger or
sidecar locators belong in that explicit environment and therefore in the
execution binding. The durable client also binds a persistence-backed
`EngineClockTarget`. Call `observe_clock(run_id)` first,
then pass the returned opaque reference with a driver owner and positive TTL to
`start`, `resume`, `takeover`, or `release`. The SDK neither reads local time
nor seals Clock receipts. The engine also provides the seven bounded
`run_index_page`/`run_current`/child-page/`run_item` reads, `signal`, and
`resolve_effect`, `cancel`, and `evolve`; Effect resolution and cancellation
return complete Rust-issued receipts with the exact accepted command nested
beside the authoritative provider outcome and content receipt. The SDK compares
that command to the echoed request but does not re-hash Rust-owned result or
reason Artifacts. Effect-resolution receipts do not duplicate the Run's world
settlement; a provider `NotApplied` result is the closed `effect_not_applied`
boundary with its exact content-addressed intent. `evolve` returns a
`EvolutionCommit` that retains the observed revision, required-nullable
committed revision, and exact persistence receipt containing the admitted
authority, semantic command, typed outcome, and mutation set. The Rust durable
runtime remains the only reducer.
Each query passes the caller's required-null revision/cursor and explicit item
or canonical-byte budget unchanged. Responses bind the exact revision and
StateRoot; the SDK exposes no full Run/domain mirror or query identity. Each
request carries exactly its command's authority: queries, signals, and
cancellation carry Store only; Effect resolution carries Store plus executor;
Run execution carries Store, executor, and Clock. Live evolution similarly
includes only the migration adapter or shadow driver selected by that command,
while both provider members remain explicit nullable wire fields. Each non-null
provider binds its semantic identity and revision to an exact process target
with the same pinned revision, even when the client has both providers
configured.
Use `EngineStoreTarget::sqlite` or a custom `Engine` transport for other stores.
Custom transports implement one `exchange` over `EngineRequestSnapshot` and
return `EngineTransportSuccess` with the complete accepted request echo plus
raw response; operation-specific bare payload methods are not transport
authority. Queries need no executor. Migration and shadow variants accept exact-revision
process targets.

`CliEngine` owns one direct Child handle and keeps one absolute deadline across
process exit plus bounded stdin/stdout/stderr completion. Timeout or
cancellation closes local pipes and kills the direct child if it is still
unreaped. An explicit timeout override must be positive; zero fails as local
validation before process spawn. The official Engine/executor watchdog owns descendant closure. Stdout uses the
Runtime-owned 128 MiB plus 32-byte framing response-envelope bound and stderr its independent 1 MiB
diagnostic bound. `EngineCancellation` linearizes preflight, launch,
cancellation and admitted completion; there is no public atomic-flag launch
race. Completed
boundaries are admitted only with an exact Plan content ID, lowercase
projection digest, ordered effect content IDs, and the closed
`pre:<safe-epoch>:<event-content-id>` token.

Every `telic.engine/1` success is correlated only by the exact request echoed by the Engine.
The SDK still validates the returned object itself, but it does not reseal a
Plan or Resource candidate or compare a locally derived identity as a second
correlation channel. Valid structured failures are preserved exactly; a
malformed failure after a mutating request is an unknown world outcome that
requires reconciliation.

Embedded `CliEngine::run` accepts the same complete `EnginePluginTarget`; there
is no path-only overload or ambient process configuration authority.

The facade also exposes the complete provider-neutral virtual archive wire:
occurrence and historical-command proofs, the typed archived command,
cumulative work/command index proofs, and work-resolution receipts. Machine
reducer and Store archive internals remain in the advanced `telic-core` and
`telic-durable` crates.

See the [repository README](https://github.com/telic-framework/telic) for the
complete quick start, execution model, profile boundaries, and plugin APIs.

## Strongly Typed Layer 2 Facade & Optional Schema Derivation

The `telic` crate exposes an optional zero-protocol-change Layer 2 facade built
on top of the frozen `telic.ir/1` and `telic.engine/1` contracts:

- `TypedFlowBuilder<In, Out>`, `ComponentKey<In, Out>`, `EffectKey<In, Out>`,
  and `Binding<T>` emit byte-identical `PlanCandidate` JSON and seal to the
  exact same `PlanId` as `FlowBuilder`.
- `seal_typed`, `run_typed`, `DurableEngine::start_typed`, `resume_typed`,
  `takeover_typed`, `release_typed`, `signal_typed`, `cancel_typed`,
  `resolve_effect_typed`, `decode_result`, `decode_artifact_json`, and
  `TypedPluginRouter` enforce compile-time input/output types across strict JSON
  boundaries via `TypedEncoder`/`TypedDecoder` (`JsonCodec` by default).
- Enabling the optional default-off `schemars` feature adds
  `schema_for_type::<T>()`, `TypedFlowBuilder::derived`, `ComponentKey::derived`,
  and `EffectKey::derived`. Derived schemas strip non-deterministic `$schema`
  and `title` metadata, reject external `$ref`, and clamp integer bounds to
  Telic's 53-bit safe integer range (`-9007199254740991..=9007199254740991`).
  When a Plan must seal to an identical cross-language `PlanId` across Rust, Go,
  TypeScript, and Python, author explicit shared Draft 2020-12 JSON Schemas
  rather than relying on language-specific schema derivation.

### Unreleased `0.1.0` Source Migration Notes

- `DurableEngine::start`, `resume`, `takeover`, and `release` now return
  `EngineResult<DurableBoundary>` directly instead of `DurableResponse`.
- `DurableEngine::signal` returns `EngineResult<WaitActivationReceipt>`,
  `resolve_effect` returns `EngineResult<EffectResolutionReceipt>`, and `cancel`
  returns `EngineResult<CancellationReceipt>`.
- Low-level `Engine::execute_durable` continues to return `EngineResult<DurableResponse>`.
