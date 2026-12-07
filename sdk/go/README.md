# Telic Go SDK

The Go module authors the same `telic.ir/1` candidates as the other SDKs and
uses the installed Rust CLI as its only Engine authority.

Until this terminal generation is published, build the CLI and use the Go
module from the same reviewed source checkout. Do not pair this source API with
the older `0.2.0` packages.

```sh
cargo build -p telic-cli
cd sdk/go && go test ./...
```

```go
engine := telic.CliEngine{}
candidate := telic.NewFlow("hello", telic.EmptyObjectSchema(), telic.EmptyObjectSchema()).
    Component(
        "example.echo",
        telic.EmptyObjectSchema(),
        telic.EmptyObjectSchema(),
        telic.ComponentOutputArtifactKind,
        map[string]string{"capability": "echo"},
    ).
    Call("call.echo", "example.echo", telic.InputExpr(), "message").
    Finish(telic.BindingExpr("message"))

plan, err := engine.Seal(candidate)

plugin := telic.ProcessPlugin(telic.EngineProcessConfig{
    Executable:       "/absolute/path/to/plugin",
    Arguments:        []string{},
    Environment:      map[string]string{},
    WorkingDirectory: nil,
    RuntimeClosure:   map[string]string{"component-runtime": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},
    TimeoutMS:        60_000,
    MessageLimit:     8 * 1024 * 1024,
    ClosureLimit:     64 * 1024 * 1024,
})
input := telic.MustMarshalJSONValue(map[string]string{"message": "hello"})
outcome, err := engine.Run(plan, input, plugin, "run:hello")
```

The fourth `Component` argument is the required Plan-owned output Artifact
kind; the SDK has no default. A Resource-producing component instead declares
the exact `telic.typed-json/sha256-...` kind derived from the sealed Resource
Handle contract, never the logical framework type key. The Engine validates the
returned value against the declared output schema before canonical JSON is
stored under that kind.

`DurableEngine` exposes real `Start`, `RunIndexPage`, `RunCurrent`, bounded Run
child pages, exact `RunItem`, `Resume`, `Takeover`, `Signal`, `Release`,
`ResolveEffect`, `Cancel`, and `Evolve` operations over a configured
durable store and immutable process plugin. No separate generic control-submit
interface is provided. `Finish` returns a deep-frozen
candidate: later builder changes cannot mutate it. `CliEngine` intentionally
has no `context.Context`: its finite `Timeout` is the only deadline authority,
and a one-shot `EngineCancellation` is the only cancellation authority. Bind
`NewEngineCancellation()` through `CliEngine.Cancellation` and call `Cancel()`.
Cancellation-first never starts the CLI and returns the safe `cancelled`
failure; launch-first terminates the owned direct Child and preserves the
read-versus-mutation interruption classification. Deadline loss preserves the
same structured classification, including `unknown_world_outcome` for a lost
mutating response. Cancellation arbitrates completion only after a success or
remote failure is fully validated; it never masks a local transport, I/O,
overflow, timeout, kill, wait, or termination failure.
Every query carries explicit revision/cursor and item/byte bounds and returns
one revision/StateRoot-pinned response; there is no query ID or full
Run/domain mirror.
Interruption immediately kills the official direct Child, closes all three
parent pipe endpoints, and reaps that child. The Engine/executor watchdog owns
descendant closure; the SDK never signals a raw PID or PGID after reaping.
Natural Engine exit is observed with `waitid(WNOWAIT)` and `Cmd.Wait` is the
single reaper after the bounded request writer and local stdout/stderr EOF.
Leader exit closes local stdin, so a descendant that inherited but never reads
the pipe cannot strand the SDK. The first stdout/stderr overflow wakes the same
owner, which kills and reaps the direct Child before returning the exact stream
limit failure. A wait-authority failure follows that same synchronous
kill/close/reap path; no request leaves `Cmd.Wait` in a background goroutine.
Compact Engine stdout is bounded to the 128 MiB plus 32-byte framing response envelope while
diagnostic stderr has its independent 1 MiB bound. A complete valid failure is
decoded before nonzero exit status; success still requires a complete request
write and zero status.
Cancellation and effect reconciliation return request-bound typed receipts;
the SDK validates Rust-issued Artifact references without recomputing them.
Applied Effect summaries, full leaves, exact Run items, and resolution receipts
require one non-null `telic.effect-result/1` Artifact; every non-applied state
uses JSON `null` for that result.
Effect-resolution receipts do not duplicate Run world settlement, and a
provider `NotApplied` result is exposed as the closed `effect_not_applied`
boundary with its exact content-addressed intent. A dual-configured evolution
client sends only the pinned migration or shadow provider required by the exact
nested command; all other commands send neither.
Strict JSON rejects invalid UTF-8 and unpaired surrogate escapes before a
request can start. Caller-defined JSON and text marshalers are rejected rather
than invoked across this boundary, preventing silent UTF-8 replacement and
stateful double encoding.
Store targets keep provider, location, and optional domain as an open transport
boundary. `DirectoryStore` and `SQLiteStore` select the current official
generations, while Engine ingress decides provider support. Queries omit the
executor. Migration and shadow commands accept exact-revision process targets.
The zero-value CLI transport installs a 30-second SDK deadline; a positive
Timeout overrides it. There is no caller Context deadline or second
cancellation route. The process/I/O timeout begins only after `Cmd.Start`
succeeds; pre-launch validation does not create another deadline race.
Every process target carries the complete ambient-cleared realization shown
above; there is no path-only `Run` or location-only plugin target. Use
`PinnedProcessPlugin` for migration and shadow providers.

Wait activation, cancellation, and Effect reconciliation return complete nested
receipts. Cancellation and Effect receipts retain the exact requested command;
Effect dispatches, component occurrences, and reconciliation commands all bind
the provider occurrence with an exact lowercase SHA-256 content ID.
Effect receipts separately retain the provider's actual resolution and value.
The SDK validates receipt IDs and Artifact references without deriving them.
`DurableEngine.Evolve` sends no process target for registry/rollout operations
and selects exactly one pinned migration or shadow target only when required.

Virtual scheduling helpers author typed claim, renewal, recovery, and Run-weight
commands. Compaction authoring requires the Rust-issued command ID, complete
bounded selections, and exact archive binding/revision. Region migration Plans
retain the immutable provider revision. The Go SDK exposes finite DTOs, not a
Virtual runtime, archive/migration provider, or complete persistence-receipt
transport. Rust alone selects work, resolves the pinned Plan, verifies archive
evidence, and admits claims; these helpers do not add Virtual operations to
`CliEngine` or `DurableEngine`.

## Strongly Typed Layer 2 Facade & Schema Derivation

The Go module stays on `go 1.26.0` with zero third-party dependencies and exposes
closed native types across its entire public API:

- Closed AST and schema types (`Schema` supporting Draft 2020-12 boolean and
  object schemas, `Expression`, `WaitSpec`, `Step`), validated dynamic payloads
  (`JSONValue`), closed string enum types, and generic `DurableQueryPage[T]`
  eliminate `map[string]any` and value-level `any` from the public API.
- `EngineTransport` (`Exchange(EngineRequestSnapshot) (EngineTransportSuccess, error)`)
  decouples `DurableEngine` and transport helpers (`SealPlan`, `RunPlan`, etc.)
  from subprocess execution so callers can supply custom or in-memory transports.
- Layer 2 generics (`TypedFlowBuilder[In, Out]`, `TypedPlanCandidate[In, Out]`,
  `TypedPlan[In, Out]`, `ComponentRef[In, Out]`, `EffectRef[In, Out]`,
  `Binding[T]`, `Codec[T]`/`JSONCodec[T]`) and package-level functions
  (`SealTyped`, `RunTyped`, `StartTyped`, `ResumeTyped`, `TakeoverTyped`,
  `ReleaseTyped`, `SignalTyped`, `CancelTyped`, `ResolveEffectTyped`,
  `DecodeResult`, `DecodeArtifact`) emit byte-identical `PlanCandidate` JSON to
  `FlowBuilder`.
- Optional stdlib-reflection `SchemaFor[T]()` derives deterministic Draft 2020-12
  schemas with 53-bit safe integer bounds and rejects channels, functions, and
  cyclic types. For Plans that must seal to an identical `PlanId` across
  languages, share explicit Draft 2020-12 JSON Schemas.

### Unreleased `0.1.0` Source Migration Notes

- `Expression`, `WaitSpec`, `Step`, `Schema`, and `JSONValue` replace earlier
  `map[string]any` / `any` / `json.RawMessage` fields across `FlowBuilder`,
  `PlanCandidate`, `ExecutionResult`, and durable controls.
- `DurableEngine.Start`, `Resume`, `Takeover`, and `Release` now return
  `(DurableBoundary, error)`; `Signal` returns `(WaitActivationReceipt, error)`;
  `ResolveEffect` returns `(EffectResolutionReceipt, error)`; `Cancel` returns
  `(RunCancellationReceipt, error)`.
- `DurableEngine.RunIndexPage` and child page methods return typed
  `DurableQueryPage[Durable*Summary]` values; `RunCurrent` returns
  `DurableRunCurrentRead`; `RunItem` returns `DurableRunItemRead`.
- `DurableEngine.ObserveClock` now returns a structured `*EngineFailure` on
  validation or transport errors.
- `DurableEngine.Transport` accepts any `EngineTransport` (defaulting to
  `CliEngine`).
