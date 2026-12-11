# SDKs and Multi-Language Integration

**Status:** `partial` (source-implemented across Rust, TypeScript, Python, and Go against the terminal `telic.engine/1` contract; final frozen-tree validation and package publication are pending). Always build the CLI Engine and consume any SDK from the **same reviewed source checkout** — older `0.2.0` registry artifacts are incompatible.

Telic exposes four official language SDKs over one shared semantic boundary:

- **Rust:** [`crates/telic-sdk`](../crates/telic-sdk/README.md) (`telic`)
- **TypeScript:** [`sdk/typescript`](../sdk/typescript/README.md) (`telic`)
- **Python:** [`sdk/python`](../sdk/python/README.md) (`telic`)
- **Go:** [`sdk/go`](../sdk/go/README.md) (`sdk/go`)

None of the SDKs implements a second semantic reducer or computes canonical identities locally. Every SDK authors the exact same frozen `telic.ir/1` candidate JSON and communicates with the Rust Engine over `telic.engine/1` (or a custom `EngineTransport` speaking that same complete exchange seam).

```mermaid
flowchart LR
    ts["TypeScript SDK<br/>sdk/typescript"]
    py["Python SDK<br/>sdk/python"]
    rs["Rust SDK<br/>crates/telic-sdk"]
    go["Go SDK<br/>sdk/go"]
    eng["Trusted Rust Engine<br/>telic rpc (telic.engine/1)<br/>Echoes exact accepted request + closed response"]
    core["telic-core & telic-durable<br/>Seals identical PlanId · Admits CAS · Replays"]

    ts -->|"64 MiB max request"| eng
    py -->|"64 MiB max request"| eng
    rs -->|"64 MiB max request"| eng
    go -->|"64 MiB max request"| eng
    eng --> core
```

## 1. Prerequisites from a source checkout

Build the matching Rust CLI Engine once from the repository root:

```sh
cargo build -p telic-cli
```

Then prepare your target language SDK from the same checkout:

| Language | Build / test command | Package location |
| --- | --- | --- |
| Rust | `cargo test -p telic` (and `--features schemars --test typed`) | `crates/telic-sdk` |
| TypeScript | `pnpm --dir sdk/typescript install --frozen-lockfile && pnpm --dir sdk/typescript run build && pnpm --dir sdk/typescript test` | `sdk/typescript` |
| Python | `uv run --project sdk/python --frozen python -m unittest discover -s sdk/python/tests` | `sdk/python` |
| Go | `(cd sdk/go && go vet ./... && go test ./...)` | `sdk/go` |

To verify cross-language protocol parity and the machine-checked typing budget (`tests/harness/sdk-type-budget.json`, including `mypy --strict`, `tsc`, `go doc -all`, Rust `compile_fail` doctests, and negative compile-time type tests), run `./scripts/verify-sdk.sh <rust|typescript|python|go>` or `python3 scripts/verify_sdk_typing.py --language <rust|typescript|python|go>`.

## 1.5. Quick start: Layer 3 ergonomic facade (`SimpleFlow`, `LocalApp`, `EffectProfiles`)

If you want to run a real workflow locally in 15 lines without writing manual JSON Schemas, artifact kinds, or custom `telic.plugin/1` subprocess binaries, start with **Layer 3**:

- **Semantic `EffectProfile` presets:** `readOnly` / `read_only`, `onCommit` / `on_commit`, `onCommitIrreversible` / `on_commit_irreversible`, and `requiresApproval` / `requires_approval`.
- **Zero-boilerplate `SimpleFlow` / `defineFlow`:** supplies default open object schemas (`{"type": "object"}`) and `telic.component-output/1`, compiling to the **exact same `telic.ir/1` JSON and `PlanId`** as Layer 1 and Layer 2.
- **In-process `LocalApp`:** registers plain functions/closures in TypeScript, Python, Go, or Rust and bridges them cleanly to the real Rust Engine (with `unknown -> reconcile` support and one-line local SQLite durability via `runDurable` / `run_durable`).

| Language | Layer 3 authoring & local runner symbols |
| --- | --- |
| **TypeScript** (`sdk/typescript`) | `defineFlow`, `SimpleFlow` (`.verifiedScope`), `SimpleRegionBuilder`, `EffectProfiles`, `discoverCliEngine`, `LocalApp` (`.component`, `.effect`, `.run`, `.runDurable`) |
| **Python** (`sdk/python`) | `define_flow`, `SimpleFlow` (`.verified_scope`), `SimpleRegionBuilder`, `EffectProfiles`, `discover_cli_engine`, `LocalApp` (`@app.component`, `.effect`, `.run`, `.run_durable`) |
| **Rust** (`crates/telic-sdk`) | `SimpleFlow` (`.verified_scope`), `SimpleRegionBuilder`, `LocalApp` (`.component`, `.effect`, `.run`, `.serve_stdio`), `SimpleEffectOutcome`, `SimpleReconcileOutcome`, `effect_read_only`, `effect_on_commit`, `effect_on_commit_irreversible`, `effect_requires_approval` |
| **Go** (`sdk/go`) | `NewSimpleFlow`, `SimpleCall`, `SimpleEffect`, `SimpleVerifiedScope`, `SimpleRegionBuilder`, `EffectProfileReadOnly`, `EffectProfileOnCommit`, `EffectProfileOnCommitIrreversible`, `EffectProfileRequiresApproval`, `DiscoverCliEngine`, `PluginServer`, `LocalPluginTarget`, `MaybeServeLocalBridge`, `LocalApp`, `RunLocal` |

## 2. Authoring and sealing one Flow in all four languages (Layer 1)

Every component declaration requires an explicit Plan-owned `output_artifact_kind` — there is no implicit default:

- Ordinary components use `"telic.component-output/1"`.
- Resource-producing components use the exact `"telic.typed-json/sha256-..."` kind derived from the sealed Resource Handle contract.

The same Flow candidate authored in any of the four SDKs seals to the exact same content-addressed `plan_id`:

### TypeScript

```ts
import { CliEngine, FlowBuilder } from "./sdk/typescript/dist/src/index.js";

const candidate = new FlowBuilder("hello", {}, {})
  .component(
    "example.echo",
    {},
    {},
    "telic.component-output/1",
    { capability: "echo" },
  )
  .call("call.echo", "example.echo", { kind: "input" }, "message")
  .finish({ kind: "binding", name: "message" });

const plan = await new CliEngine("./target/debug/telic").seal(candidate);
console.log(plan.plan_id);
```

### Python

```python
from telic import CliEngine, FlowBuilder

candidate = (
    FlowBuilder("hello", {}, {})
    .component(
        "example.echo",
        {},
        {},
        "telic.component-output/1",
        {"capability": "echo"},
    )
    .call("call.echo", "example.echo", {"kind": "input"}, "message")
    .finish({"kind": "binding", "name": "message"})
)

plan = CliEngine("./target/debug/telic").seal(candidate)
print(plan["plan_id"])
```

### Rust

```rust
use std::collections::BTreeMap;
use serde_json::json;
use telic::{COMPONENT_OUTPUT_ARTIFACT_KIND, CliEngine, Engine, Expression, FlowBuilder};

let candidate = FlowBuilder::new("hello", json!({}), json!({}))
    .component(
        "example.echo",
        json!({}),
        json!({}),
        COMPONENT_OUTPUT_ARTIFACT_KIND,
        BTreeMap::from([("capability".to_owned(), "echo".to_owned())]),
    )
    .call("call.echo", "example.echo", Expression::Input, "message")
    .finish(Expression::Binding {
        name: "message".to_owned(),
    });

let plan = CliEngine::new("./target/debug/telic").seal(&candidate)?;
println!("{}", plan.plan_id);
```

### Go

```go
engine := telic.CliEngine{Executable: "./target/debug/telic"}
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
```

To declare reusable local definitions inside the same immutable Plan, use `definition(...)` and `invoke(...)`. Cross-Plan `latest_compatible` module linking is performed only by the Rust live-evolution controller, never inside an SDK.

## 3. Strongly typed Layer 2 facade and schema derivation

**Status:** `implemented` (in the current source checkout across all four SDKs, with zero protocol or wire-format changes).

Every SDK pairs its closed Layer 1 protocol API with an opt-in Layer 2 typed facade. Layer 2 attaches compile-time input/output and binding types (`In`, `Out`, `T`) plus strict JSON codecs at the SDK boundary while emitting **byte-identical `PlanCandidate` JSON** and sealing to the **exact same `PlanId`** as Layer 1 `FlowBuilder`.

### What is implemented per language

| Language | Layer 2 authoring & execution helpers | Optional schema derivation (opt-in) | Extra runtime deps |
| --- | --- | --- | --- |
| **Rust** (`telic`) | `TypedFlowBuilder<In, Out>`, `TypedPlanCandidate<In, Out>`, `TypedPlan<In, Out>`, `ComponentKey<In, Out>`, `EffectKey<In, Out>`, `Binding<T>`, `TypedEncoder`/`TypedDecoder`/`TypedCodec`/`JsonCodec`, `seal_typed`, `run_typed`, `DurableEngine::{start_typed, resume_typed, takeover_typed, release_typed, signal_typed, cancel_typed, resolve_effect_typed}`, `decode_result`, `decode_result_with`, `decode_artifact_json`, `TypedPluginRouter` | Default-off `schemars` Cargo feature: `schema_for_type::<T>()`, `TypedFlowBuilder::derived`, `ComponentKey::derived`, `EffectKey::derived` | None by default (`schemars` opt-in) |
| **TypeScript** (`telic`) | `TypedFlowBuilder<In, Out>`, `TypedPlanCandidate<In, Out>`, `TypedPlan<In, Out>`, `ComponentRef<In, Out>`/`componentRef`, `EffectRef<In, Out>`/`effectRef`, `Binding<T>`, `TypedCodec<T>`/`jsonCodec`, `sealTyped`, `runTyped`, `startTyped`, `resumeTyped`, `takeoverTyped`, `releaseTyped`, `signalTyped`, `cancelTyped`, `resolveEffectTyped`, `decodeResult`, `decodeArtifactJson` | Structural `StandardJSONSchemaV1` (`~standard`) interop: `schemaFromStandard`, `codecFromStandard`, `TypedFlowBuilder.fromStandard` (works with Zod v4, Valibot, ArkType) | Zero runtime dependencies |
| **Python** (`telic`) | PEP 695 `TypedFlowBuilder[In, Out]`, `TypedPlanCandidate[In, Out]`, `TypedPlan[In, Out]`, `ComponentRef[In, Out]`, `EffectRef[In, Out]`, `Binding[T]`, `TypedCodec[T]`/`json_codec`, `seal_typed`, `run_typed`, `start_typed`, `resume_typed`, `takeover_typed`, `release_typed`, `signal_typed`, `cancel_typed`, `resolve_effect_typed`, `decode_result`, `decode_artifact_json` | Stdlib dataclass helpers: `schema_from_dataclass`, `dataclass_codec`, `TypedFlowBuilder.from_dataclasses`, `ComponentRef.from_dataclasses` | Zero runtime dependencies (`py.typed`, `mypy --strict`) |
| **Go** (`sdk/go`, `go 1.26.0`) | `TypedFlowBuilder[In, Out]`, `TypedPlanCandidate[In, Out]`, `TypedPlan[In, Out]`, `ComponentRef[In, Out]`, `EffectRef[In, Out]`, `Binding[T]`, `Codec[T]`/`JSONCodec[T]`, package-level generic helpers `NewTypedFlow`, `DeclareComponent`, `CallComponent`, `DeclareEffect`, `ProposeEffect`, `SealTyped`, `RunTyped`, `RunTypedWithCodec`, `StartTyped`, `StartTypedWithCodec`, `ResumeTyped`, `TakeoverTyped`, `ReleaseTyped`, `SignalTyped`, `CancelTyped`, `ResolveEffectTyped`, `JSONResourceTyped`, `DecodeResult`, `DecodeArtifact` | Stdlib reflection helpers: `SchemaFor[T]()`, `NewTypedFlowDerived`, `NewComponentRefDerived`, `NewEffectRefDerived` | Zero third-party dependencies |

### Real Layer 2 authoring and sealing examples

#### TypeScript

```ts
import {
  CliEngine,
  COMPONENT_OUTPUT_ARTIFACT_KIND,
  componentRef,
  jsonCodec,
  Schema,
  sealTyped,
  TypedFlowBuilder,
} from "./sdk/typescript/dist/src/index.js";

interface EchoPayload {
  message: string;
}

const echoSchema: Schema = {
  type: "object",
  properties: { message: { type: "string" } },
  required: ["message"],
  additionalProperties: false,
};

const echoCodec = jsonCodec<EchoPayload>(
  (v) => {
    if (v === null || typeof v !== "object" || Array.isArray(v) || typeof v.message !== "string") {
      throw new Error("expected EchoPayload");
    }
    return { message: v.message };
  },
  (v) => ({ message: v.message }),
);

const echoComponent = componentRef<EchoPayload, EchoPayload>({
  id: "example.echo",
  inputSchema: echoSchema,
  outputSchema: echoSchema,
  inputCodec: echoCodec,
  outputCodec: echoCodec,
  outputArtifactKind: COMPONENT_OUTPUT_ARTIFACT_KIND,
  requirements: { capability: "echo" },
});

const flow = new TypedFlowBuilder<EchoPayload, EchoPayload>(
  "hello",
  echoSchema,
  echoSchema,
  echoCodec,
  echoCodec,
).component(echoComponent);
const message = flow.call("call.echo", echoComponent, flow.inputExpr(), "message");
const candidate = flow.finishBinding(message);

const engine = new CliEngine("./target/debug/telic");
const plan = await sealTyped(engine, candidate);
// Or execute end-to-end with compile-time In/Out checking:
// const outcome = await runTyped(engine, plan, { message: "hello" }, plugin, "run:hello");
```

#### Python

```python
from dataclasses import dataclass
from telic import (
    COMPONENT_OUTPUT_ARTIFACT_KIND,
    CliEngine,
    ComponentRef,
    Schema,
    TypedFlowBuilder,
    dataclass_codec,
    seal_typed,
)

@dataclass(frozen=True)
class EchoPayload:
    message: str

echo_schema: Schema = {
    "type": "object",
    "properties": {"message": {"type": "string"}},
    "required": ["message"],
    "additionalProperties": False,
}
echo_codec = dataclass_codec(EchoPayload)
echo_comp = ComponentRef[EchoPayload, EchoPayload](
    operation_id="example.echo",
    input_schema=echo_schema,
    output_schema=echo_schema,
    input_codec=echo_codec,
    output_codec=echo_codec,
    output_artifact_kind=COMPONENT_OUTPUT_ARTIFACT_KIND,
    requirements={"capability": "echo"},
)

flow = TypedFlowBuilder[EchoPayload, EchoPayload](
    "hello", echo_schema, echo_schema, echo_codec, echo_codec
).component(echo_comp)
message = flow.call("call.echo", echo_comp, flow.input_expr(), "message")
candidate = flow.finish_binding(message)

plan = seal_typed(CliEngine("./target/debug/telic"), candidate)
print(plan.plan_id())
```

#### Rust

```rust
use std::collections::BTreeMap;
use serde::{Deserialize, Serialize};
use serde_json::json;
use telic::{
    COMPONENT_OUTPUT_ARTIFACT_KIND, CliEngine, ComponentKey, Expression,
    TypedFlowBuilder, seal_typed,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EchoPayload {
    message: String,
}

let echo_schema = json!({
    "type": "object",
    "properties": { "message": { "type": "string" } },
    "required": ["message"],
    "additionalProperties": false
});
let echo_key = ComponentKey::<EchoPayload, EchoPayload>::new(
    "example.echo",
    echo_schema.clone(),
    echo_schema.clone(),
    COMPONENT_OUTPUT_ARTIFACT_KIND,
    BTreeMap::from([("capability".to_owned(), "echo".to_owned())]),
);

let (flow, message) = TypedFlowBuilder::<EchoPayload, EchoPayload>::new(
    "hello",
    echo_schema.clone(),
    echo_schema,
)
.declare_component(&echo_key)
.call_component("call.echo", &echo_key, Expression::Input, "message");
let candidate = flow.finish(message.expr());

let plan = seal_typed(&CliEngine::new("./target/debug/telic"), &candidate)?;
println!("{}", plan.plan_id());
```

#### Go

```go
type EchoPayload struct {
    Message string `json:"message"`
}

echoSchema, err := telic.ParseSchema(
    `{"type":"object","properties":{"message":{"type":"string"}},"required":["message"],"additionalProperties":false}`,
)
echoComp := telic.NewComponentRef[EchoPayload, EchoPayload](
    "example.echo",
    echoSchema,
    echoSchema,
    telic.ComponentOutputArtifactKind,
    map[string]string{"capability": "echo"},
)

flow := telic.NewTypedFlow[EchoPayload, EchoPayload]("hello", echoSchema, echoSchema)
telic.DeclareComponent(flow, echoComp)
message := telic.CallComponent(flow, "call.echo", echoComp, telic.InputExpr(), "message")
candidate := flow.Finish(message.Expr())

plan, err := telic.SealTyped(telic.CliEngine{Executable: "./target/debug/telic"}, candidate)
```

### Schema derivation discipline and cross-language `PlanId` stability

Because `PlanId` hashes the canonical RFC 8785 bytes of `PlanCandidate` — including every definition, component, and effect JSON Schema — derived schemas follow strict rules:

- Every schema derivation helper (`schema_for_type`, `schemaFromStandard`, `schema_from_dataclass`, `SchemaFor[T]`) normalizes Draft 2020-12 output by stripping top-level `$schema` and `title` metadata, rejecting external `$ref` (and cyclic types in Python/Go), and clamping integer bounds to Telic's shared 53-bit safe integer range (`-9007199254740991..=9007199254740991`).
- Use language-specific schema derivation only for **single-language Flows** (paired with a golden `PlanId` snapshot test so toolchain or model updates cannot silently change a Plan identity).
- When multiple languages must seal to the **exact same `PlanId`**, author explicit shared Draft 2020-12 JSON Schemas instead of deriving them independently per language.

### Explicit Layer 2 scope limits

To keep implemented behavior distinct from non-goals and future ideas:

- **`TypedPluginRouter` is Rust-only:** Only `crates/telic-sdk` exposes `TypedPluginRouter` for dispatching component calls inside a `telic.plugin/1` subprocess. TypeScript, Python, and Go do not ship a plugin-host router facade.
- **No `evolve_typed` wrapper:** `DurableEngine.evolve` already exposes strongly typed `EvolutionCommit` and closed `LiveEvolutionOutcome` variants at Layer 1 across all four SDKs.
- **No bundled third-party validator dependencies:** TypeScript supports Zod v4, Valibot, and ArkType via structural `StandardJSONSchemaV1` duck typing with zero runtime dependencies; Python uses stdlib `dataclass` only; Go uses stdlib `reflect` only; Rust keeps `schemars` behind a default-off Cargo feature.
- **No schema-to-code generator CLI:** Telic does not ship a code generator that compiles `telic.yaml` or JSON Schemas into Rust/TS/Python/Go source types.

## 4. Durable execution with `DurableEngine`

`DurableEngine` is a thin transport facade over stateful Rust `execute_durable` and `execute_live_evolution` requests. It binds three explicit transport targets:

1. **Store target** (`sqliteStore` / `directoryStore`, selecting `telic.sqlite-store/1` or `telic.directory-store/1`, or a custom provider selector).
2. **Process plugin target** (`EngineProcessConfig` — explicit absolute executable path, `arguments`, ambient-cleared `environment`, `working_directory`, `runtime_closure`, `timeout_ms`, `message_limit`, `closure_limit`). There is no path-only shorthand or ambient environment inheritance.
3. **Persistence-backed Clock target** (`sqliteClock`).

Each high-level `DurableEngine` method returns its exact narrowed protocol type rather than the wide `DurableResponse` union:

| Method group | Return type (Rust / TypeScript / Python / Go) |
| --- | --- |
| `start`, `resume`, `takeover`, `release` | `DurableBoundary` |
| `signal` | `WaitActivationReceipt` |
| `resolve_effect` / `resolveEffect` / `ResolveEffect` | `EffectResolutionReceipt` |
| `cancel` | `CancellationReceipt` (Rust) / `RunCancellationReceipt` (TS, Python, Go) |
| `run_index_page` & bounded child pages | `DurableRun*Page` (Rust) / `DurableQueryPage<Item>` (TS) / `DurableQueryPage[T]` (Python, Go) |
| `evolve` | `EvolutionCommit` with closed, strongly typed `LiveEvolutionOutcome` variants |
| Low-level `execute_durable` / `executeDurable` / `ExecuteDurable` | Full `DurableResponse` union |

Before every new driver claim (`start`, `resume`, `takeover`, `release`), obtain an opaque issued Clock reference from `observe_clock(run_id)`:

```ts
import {
  DurableEngine,
  processPlugin,
  sqliteClock,
  sqliteStore,
} from "telic";

const clock = sqliteClock(
  "./clock.sqlite",
  "clock:local",
  `sha256:${"0".repeat(64)}`,
);

const durable = new DurableEngine(
  sqliteStore("./runs.sqlite", "local"),
  processPlugin({
    executable: "/opt/telic/bin/component-plugin",
    arguments: [],
    environment: {},
    working_directory: null,
    runtime_closure: { "component-runtime": `sha256:${"a".repeat(64)}` },
    timeout_ms: 60_000,
    message_limit: 8 * 1024 * 1024,
    closure_limit: 64 * 1024 * 1024,
  }),
  clock,
);

const runId = "run:example";
const clockRef = await durable.observeClock(runId);
const boundary = await durable.start(runId, candidate, input, {
  owner: "driver:example",
  clock: clockRef,
  ttl: 30,
});
```

### Narrow-authority transport discipline

Each `DurableEngine` request carries only the authority targets its command requires:

| Operation group | Targets sent on the wire |
| --- | --- |
| Bounded queries (`run_index_page`, `run_current`, child pages, `run_item`), `signal`, `cancel` | Store only (no executor, no Clock) |
| `resolve_effect` (terminal resolution of an `Unknown` effect) | Store + executor (no Clock) |
| `start`, `resume`, `takeover`, `release` | Store + executor + Clock |
| `evolve` (registry, relink, rollout, observation, gate, pin, restart) | Store only |
| `evolve` (migration or shadow) | Store + exact pinned migration **or** shadow process target only |

## 5. Dynamic payload boundaries, transport correlation, and wire bounds

Telic separates **closed protocol types** from **intentional dynamic payload boundaries**, enforced in CI by [`scripts/verify_sdk_typing.py`](../scripts/verify_sdk_typing.py) and [`tests/harness/sdk-type-budget.json`](../tests/harness/sdk-type-budget.json):

- **Zero weak types on closed protocol surfaces:** IR AST nodes (`Expression`, `Step`, `WaitSpec`, `EffectProfile`), durable commands, receipts, query summaries, `LiveEvolutionOutcome`, and `EngineFailure` categories/phases/retry dispositions are closed native types across all four SDKs (zero public `any`, `map[string]any`, `interface{}`, exported `Record<string, unknown>`, `@ts-ignore`, or `# type: ignore` in closed protocol modules).
- **Five intentional dynamic boundaries (preserved by contract):**
  1. **Strict wire echo raw bytes** (`EngineRequestSnapshot` / `EngineTransportSuccess`) — keeps the exact serialized JSON wire so omitted vs. explicit `null`, array order, and exact decimal evidence are verified before typed admission.
  2. **Schema-polymorphic user JSON payloads** — Layer 1 Run inputs, `ExecutionResult.value`, signal payloads, cancellation reasons, `InlineData`, and `CriterionVerdict` evidence remain schema-polymorphic (`serde_json::Value` in Rust, `Json` in TypeScript/Python, strict-validated `JSONValue` in Go) because one `CliEngine`/`DurableEngine` drives multiple differently-typed Plans. Use Layer 2 (`run_typed`, `start_typed`, `signal_typed`, `cancel_typed`, `decode_result`) for compile-time typed payloads.
  3. **Draft 2020-12 JSON Schema documents** — Layer 1 builders accept arbitrary valid boolean (`true`/`false`) or object Draft 2020-12 schemas (`serde_json::Value` in Rust, `Schema` in TypeScript, Python, and Go).
  4. **Opaque Artifact bytes** — `ArtifactRecord.bytes` stays schema-free on the wire and is decoded on demand via `decode_artifact_json` / `decodeArtifactJson` / `DecodeArtifact` after artifact-identity integrity verification.
  5. **Compile-time generic type parameters** — Layer 2 generics (`In`, `Out`, `T`) are erased before wire serialization so `telic.ir/1` and `telic.engine/1` bytes never change.

Every SDK enforces identical `telic.engine/1` wire safety rules:

- **Exact request echo correlation:** Every Engine success response echoes the complete strictly decoded inner `EngineRequest` alongside its closed response. Each SDK compares that echo structurally (preserving omitted vs. explicit `null`, array order, and exact decimal evidence) against the exact JSON value it serialized and sent before exposing any payload.
- **No inferred retry after mutation begins:** A timeout, cancellation, broken pipe, or malformed/mismatched echo after a mutating request starts returns `unknown_world_outcome` with retry disposition `reconcile` — never silent retry.
- **Closed size & JSON limits:**
  - Compact request envelope: max **64 MiB** (echo pre-checked against `64 MiB - 48 bytes`).
  - Success response payload: max **64 MiB**; complete response envelope: max **128 MiB + 32 bytes** compact framing.
  - Diagnostic stderr: independent **1 MiB** limit; stderr and process exit status are never a second semantic error channel (a complete valid failure on stdout takes precedence over nonzero exit status).
  - Strict JSON: unique keys, finite numbers, exact safe integers (`-9007199254740991..=9007199254740991`), max nesting depth **128**, max number token **256 bytes**.
- **Custom transports:** Applications embedding Telic over another transport implement one single `exchange(request) -> { request, response }` seam returning the complete accepted request echo plus closed response (Rust `trait Engine`, TypeScript `EngineTransport`, Python `EngineTransport`, Go `EngineTransport`).

## 6. Cross-language capability parity matrix

Following the separation between shared protocol surfaces and Rust-owned runtime internals, here is the exact capability matrix across all four SDKs:

| Capability | Rust (`telic`) | TypeScript | Python | Go | Notes |
| --- | --- | --- | --- | --- | --- |
| `FlowBuilder` (`telic.ir/1`, reusable definitions, scopes, boolean/object Draft 2020-12 schemas) | Implemented | Implemented | Implemented | Implemented | Identical `PlanId` sealed by Rust |
| `ResourceBuilder` (`telic.resource/1` & handoff) | Implemented | Implemented | Implemented | Implemented | Sealed by Rust Engine |
| `CliEngine` & custom `EngineTransport` full-echo seam | Implemented | Implemented | Implemented | Implemented | Speaks `telic.engine/1` |
| `DurableEngine` (`observe_clock`, narrowed `start`/`resume`/`takeover`/`release`/`signal`/`resolve_effect`/`cancel`, typed bounded queries) | Implemented | Implemented | Implemented | Implemented | Stateful Rust `execute_durable` |
| `DurableEngine.evolve` (`telic.live-evolution-control/1` -> `EvolutionCommit` + typed `LiveEvolutionOutcome`) | Implemented | Implemented | Implemented | Implemented | Stateful Rust `execute_live_evolution` |
| Optional Layer 2 typed facade (`TypedFlowBuilder`, `TypedPlan`, `seal_typed`/`run_typed`/`start_typed`, `decode_result`, `decode_artifact_json`) | Implemented | Implemented | Implemented | Implemented | Zero protocol change; byte-identical `PlanCandidate` |
| Optional Draft 2020-12 schema derivation | Implemented (`schemars` feature) | Implemented (`StandardJSONSchemaV1`) | Implemented (stdlib `dataclass`) | Implemented (`SchemaFor[T]`) | Opt-in; single-language Flows only for `PlanId` stability |
| `TypedPluginRouter` (`telic.plugin/1` component dispatch) | Implemented | Not exposed | Not exposed | Not exposed | Rust plugin-authoring helper only |
| Machine-checked typing budget & negative compile-time type tests | Implemented | Implemented | Implemented | Implemented | Enforced by `scripts/verify_sdk_typing.py` |
| `WaitActivationBuilder` & wire verification | Implemented | Implemented | Implemented | Implemented | Durable admission stays in Rust |
| Virtual work / scheduling command authoring DTOs | Implemented | Implemented | Implemented | Implemented | Authoring & DTOs only in TS/Py/Go |
| Virtual scheduler execution, archive/migration providers, `VirtualClaimOutcome` | Rust runtime (`telic-durable` / `telic-virtual`) | Not exposed | Not exposed | Not exposed | Rust-only runtime authority |
| Offline Machine history compaction & cold reclamation | Rust runtime (`DurableStoreControl`) | Not exposed | Not exposed | Not exposed | Explicit Rust maintenance API |
| Optional Agent interaction plugin (`plugins/agent-interaction`) | Separate Rust crate (`telic-agent`) | Not exposed | Not exposed | Not exposed | Not a framework SDK surface |

## Where to read next

- Read language-specific notes in [Rust SDK](../crates/telic-sdk/README.md), [TypeScript SDK](../sdk/typescript/README.md), [Python SDK](../sdk/python/README.md), and [Go SDK](../sdk/go/README.md).
- See [Building and binding plugins](building-plugins.md) to write external `telic.plugin/1` subprocesses invoked by `CliEngine` or `DurableEngine`.
- See [CLI and manifest reference](cli-and-manifest-reference.md) for the complete `telic.engine/1` RPC schema and CLI flags.
