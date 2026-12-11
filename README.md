# Telic

[![CI](https://github.com/telic-framework/telic/actions/workflows/ci.yml/badge.svg)](https://github.com/telic-framework/telic/actions/workflows/ci.yml)

**Durable workflows and AI agents that never blindly retry the real world.**

When a worker crashes, a payment API times out, or an AI agent proposes a
change, ordinary retry loops guess and break things. Telic keeps completed work
across restarts, turns lost external responses into `unknown -> reconcile`
instead of duplicate side effects, and gates real-world actions behind
independent verification.

> **Pre-1.0 developer preview:** single-domain durable execution, honest
> effects, bounded virtual work, live evolution, Z3 safety proofs, and four
> strongly typed SDKs (TypeScript, Python, Rust, Go) are implemented in this
> source tree, with no public release tag or package registry publication yet.
> Build from a checkout — see the [conformance status ladder](docs/conformance.md#status-ladder)
> and [roadmap](docs/roadmap.md) for exact gates and limits.

---

## Try it in 60 seconds

No accounts, models, containers, or external databases needed:

```sh
git clone https://github.com/telic-framework/telic.git
cd telic
cargo build -p telic-cli
./target/debug/telic demo
```

Real output:

```text
Telic demo: crash-reconcile (honest external effects)

Scenario         Charge $49.00 for pro-plan; drop the gateway response after dispatch.
1. call          pricing.quote -> $49.00 USD
2. effect        billing.charge dispatched (intent sha256:...)
   ! response    network response lost -> marked UNKNOWN (NOT blindly resent)
3. reconcile     queried original intent -> ResolvedApplied (ch_demo_1)

Naive retry      Would charge the card 2 times ($98.00).
Telic result     Charges applied: 1 | Reconciliations: 1 | Settlement: settled
```

Also try:
- `./target/debug/telic demo convergence` — independent oracle rejects a flawed attempt with **0 released mutations**, then verifies and commits on retry.
- `./target/debug/telic init my-flow && ./target/debug/telic apply my-flow/telic.yaml` — scaffold and run a concise sugared `telic.yaml`.
- `./target/debug/telic inspect --store sqlite --path ./state.sqlite3` — inspect persisted durable runs, occurrences, effects, and waits in a readable tree.
- `cargo run -p telic-example-durable-evaluation-campaign -- demo` — crash recovery + live policy upgrade + incompatible update blocking.

---

## Run your first flow in 15 lines

Telic's Layer 3 ergonomic facade (`defineFlow` + `LocalApp` + `EffectProfiles`)
runs plain functions in **TypeScript, Python, Rust, or Go** directly against the
Rust kernel — no boilerplate JSON Schemas, artifact kinds, or custom plugin
binaries needed.

### TypeScript

```ts
import { defineFlow, EffectProfiles, LocalApp } from "./sdk/typescript/dist/src/index.js";

const checkout = defineFlow("checkout")
  .call("step.quote", "pricing.quote", { kind: "input" }, "quote")
  .effect("step.charge", "billing.charge", EffectProfiles.onCommit(),
          { kind: "binding", name: "quote" }, "primary")
  .finishBinding("quote");

const app = new LocalApp({ executable: "./target/debug/telic" })
  .component("pricing.quote", (order) => ({ ...order, total_cents: 4900 }))
  .effect("billing.charge", {
    execute: (quote, ctx) => gateway.charge(quote, ctx.intentId),
    reconcile: (_quote, ctx) => gateway.lookup(ctx.intentId),
  });

const result = await app.run(checkout, { item: "pro-plan" });
```

### Declarative `telic.yaml` (sugared `telic.manifest/1`)

```yaml
manifest_version: "telic.manifest/1"
name: demo.convergence
flow:
  entry: verify_ledger
  components: [{ id: state_machine.propose }, { id: oracle.verify }]
  effects:    [{ id: state_machine.publish, profile: on_commit }]
  definitions:
    - id: verify_ledger
      body:
        steps:
          - id: ledger_scope
            op: scope
            convergence: { max_attempts: 4, context_bind: attempt_ctx }
            body:
              steps:
                - { id: propose, op: call, component: state_machine.propose, input: { attempt_ctx: $attempt_ctx }, bind: candidate }
                - { id: publish, op: effect, effect: state_machine.publish, occurrence: ledger-publish, input: $candidate }
              result: $candidate
            criterion:
              independent_binding: true
              steps: [{ id: verify, op: call, component: oracle.verify, input: $input, bind: verdict }]
              result: $verdict
            bind: verified
        result: $verified
```

All four SDKs (Layer 1, Layer 2, Layer 3) and sugared `telic.yaml` compile to
the **exact same frozen `telic.ir/1` Plan** and seal to the **exact same
content-addressed `PlanId`**. See [docs/sdks.md](docs/sdks.md) for Python, Rust,
and Go examples, durable SQLite runs (`app.runDurable`), and strict Layer 2
schemas.

---

## Four primitives

```text
Flow -> Run -> Result

Inside a Flow:  call | effect | wait | scope
```

| Primitive | Everyday example | Failure behavior |
| --- | --- | --- |
| `call` | Quote a price, call an LLM, transform data | Repeatable computation; safe to run again if its reply is lost before checkpoint. |
| `effect` | Charge a card, deploy code, send a message | External action with an explicit policy (`onCommit`, `readOnly`, `requiresApproval`). Lost replies become `unknown` and reconcile instead of resending. |
| `wait` | Human approval, webhook, logical timer | Durable suspension until an identified activation arrives. |
| `scope` | Verify an AI patch before pushing | Groups steps, holds `on_scope_commit` effects until commit, and optionally requires a pure `criterion` and bounded `convergence` (`1..=32` attempts). |

---

## Naive retries vs. Telic

| What goes wrong | Naive retry loop | Telic |
| --- | --- | --- |
| Payment/API times out after sending | Retries and executes twice | Marks `unknown` and reconciles the original `intent_id` |
| AI agent proposes a broken patch | Executes or pushes anyway | Aborts scope with 0 released mutations and retries with counterexamples |
| Worker crashes halfway through | Repeats expensive completed steps | Resumes from durable state and reuses finished results |
| Old worker finishes after takeover | Overwrites newer decisions | Stale execution fence rejects late output |
| Code upgrades mid-run | Quietly reinterprets earlier work | Completed work keeps its original Plan; incompatible changes fail closed |

---

## Learn at your own pace

- **Level 1 (5 min):** [Docs site](https://telic-seven.vercel.app/docs/quick-start) · [SDKs & LocalApp](docs/sdks.md) · [CLI & manifest reference](docs/cli-and-manifest-reference.md)
- **Level 2 (30 min):** [Culmination & `telic.yaml`](docs/culmination-and-manifest.md) · [Oracle verification & calibration](docs/oracle-and-calibration.md) · [Official plugins](docs/plugins.md) · [Examples](examples/durable-evaluation-campaign/README.md)
- **Level 3 (Deep dive):** [Core concepts](docs/concepts.md) · [Architecture](docs/architecture.md) · [Durable execution](docs/durable-execution.md) · [Live evolution](docs/live-evolution.md) · [Formal verification (Z3)](docs/formal-verification.md) · [Semantic specification](docs/specification.md)

## What Telic does not claim

Telic is not a distributed consensus system, does not provide replica failover,
and is not an untrusted-code isolation boundary (see [docs/conformance.md](docs/conformance.md)).
It is also not the right layer for a short, stateless request/response handler.

## Development & verification

```sh
python3 scripts/test_harness.py plan --base origin/main
./scripts/verify.sh
```

## License

Dual-licensed under [Apache-2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT) at your option.
