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
| Rust | `cargo test -p telic` | `crates/telic-sdk` |
| TypeScript | `pnpm --dir sdk/typescript install --frozen-lockfile && pnpm --dir sdk/typescript run build` | `sdk/typescript` |
| Python | `uv run --project sdk/python --frozen python -m unittest` | `sdk/python` |
| Go | `(cd sdk/go && go test ./...)` | `sdk/go` |

## 2. Authoring and sealing one Flow in all four languages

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
candidate := telic.NewFlow("hello", map[string]any{}, map[string]any{}).
    Component(
        "example.echo",
        map[string]any{},
        map[string]any{},
        "telic.component-output/1",
        map[string]string{"capability": "echo"},
    ).
    Call("call.echo", "example.echo", telic.Expression{"kind": "input"}, "message").
    Finish(telic.Expression{"kind": "binding", "name": "message"})

plan, err := engine.Seal(candidate)
```

To declare reusable local definitions inside the same immutable Plan, use `definition(...)` and `invoke(...)`. Cross-Plan `latest_compatible` module linking is performed only by the Rust live-evolution controller, never inside an SDK.

## 3. Durable execution with `DurableEngine`

`DurableEngine` is a thin transport facade over stateful Rust `execute_durable` and `execute_live_evolution` requests. It binds three explicit transport targets:

1. **Store target** (`sqliteStore` / `directoryStore`, selecting `telic.sqlite-store/1` or `telic.directory-store/1`, or a custom provider selector).
2. **Process plugin target** (`EngineProcessConfig` — explicit absolute executable path, `arguments`, ambient-cleared `environment`, `working_directory`, `runtime_closure`, `timeout_ms`, `message_limit`, `closure_limit`). There is no path-only shorthand or ambient environment inheritance.
3. **Persistence-backed Clock target** (`sqliteClock`).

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
await durable.start(runId, candidate, input, {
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

## 4. Transport correlation, bounds, and failure semantics

Every SDK enforces identical `telic.engine/1` wire safety rules:

- **Exact request echo correlation:** Every Engine success response echoes the complete strictly decoded inner `EngineRequest` alongside its closed response. Each SDK compares that echo structurally (preserving omitted vs. explicit `null`, array order, and exact decimal evidence) against the exact JSON value it serialized and sent before exposing any payload.
- **No inferred retry after mutation begins:** A timeout, cancellation, broken pipe, or malformed/mismatched echo after a mutating request starts returns `unknown_world_outcome` with retry disposition `reconcile` — never silent retry.
- **Closed size & JSON limits:**
  - Compact request envelope: max **64 MiB** (echo pre-checked against `64 MiB - 48 bytes`).
  - Success response payload: max **64 MiB**; complete response envelope: max **128 MiB + 32 bytes** compact framing.
  - Diagnostic stderr: independent **1 MiB** limit; stderr and process exit status are never a second semantic error channel (a complete valid failure on stdout takes precedence over nonzero exit status).
  - Strict JSON: unique keys, finite numbers, exact safe integers (`-9007199254740991..=9007199254740991`), max nesting depth **128**, max number token **256 bytes**.
- **Custom transports:** Applications embedding Telic over another transport implement one single `exchange(request) -> { request, response }` seam returning the complete accepted request echo plus closed response.

## 5. Cross-language capability parity matrix

Following the separation between shared protocol surfaces and Rust-owned runtime internals, here is the exact capability matrix across all four SDKs:

| Capability | Rust (`telic`) | TypeScript | Python | Go | Notes |
| --- | --- | --- | --- | --- | --- |
| `FlowBuilder` (`telic.ir/1`, reusable definitions, scopes) | Implemented | Implemented | Implemented | Implemented | Identical `PlanId` sealed by Rust |
| `ResourceBuilder` (`telic.resource/1` & handoff) | Implemented | Implemented | Implemented | Implemented | Sealed by Rust Engine |
| `CliEngine` (`seal`, `verify`, `run`, `seal_resource`, command verifiers) | Implemented | Implemented | Implemented | Implemented | Speaks `telic.engine/1` |
| `DurableEngine` (`observe_clock`, `start`, bounded queries, `resume`, `takeover`, `signal`, `release`, `resolve_effect`, `cancel`) | Implemented | Implemented | Implemented | Implemented | Stateful Rust `execute_durable` |
| `DurableEngine.evolve` (`telic.live-evolution-control/1` -> `EvolutionCommit`) | Implemented | Implemented | Implemented | Implemented | Stateful Rust `execute_live_evolution` |
| `WaitActivationBuilder` & wire verification | Implemented | Implemented | Implemented | Implemented | Durable admission stays in Rust |
| Virtual work / scheduling command authoring DTOs | Implemented | Implemented | Implemented | Implemented | Authoring & DTOs only in TS/Py/Go |
| Virtual scheduler execution, archive/migration providers, `VirtualClaimOutcome` | Rust runtime (`telic-durable` / `telic-virtual`) | Not exposed | Not exposed | Not exposed | Rust-only runtime authority |
| Offline Machine history compaction & cold reclamation | Rust runtime (`DurableStoreControl`) | Not exposed | Not exposed | Not exposed | Explicit Rust maintenance API |
| Optional Agent interaction plugin (`plugins/agent-interaction`) | Separate Rust crate (`telic-agent`) | Not exposed | Not exposed | Not exposed | Not a framework SDK surface |

## Where to read next

- Read language-specific notes in [Rust SDK](../crates/telic-sdk/README.md), [TypeScript SDK](../sdk/typescript/README.md), [Python SDK](../sdk/python/README.md), and [Go SDK](../sdk/go/README.md).
- See [Building and binding plugins](building-plugins.md) to write external `telic.plugin/1` subprocesses invoked by `CliEngine` or `DurableEngine`.
- See [CLI and manifest reference](cli-and-manifest-reference.md) for the complete `telic.engine/1` RPC schema and CLI flags.
