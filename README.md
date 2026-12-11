# Telic

[![CI](https://github.com/telic-framework/telic/actions/workflows/ci.yml/badge.svg)](https://github.com/telic-framework/telic/actions/workflows/ci.yml)

**Long-running computation that evolves safely, scales boundedly, and converges on verified goals.**

Telic separates program meaning (content-addressed `telic.ir/1` Plans) from
concrete execution bindings so long-running systems and autonomous agents can:

1. **Evolve live (`latest_compatible`)** — upgrade policies, models, or subflows
   while work is in flight, keep completed history pinned to its original
   `PlanId`, and block incompatible updates that widen effects or authority.
2. **Scale boundedly (`StateRoot` + virtual frontiers)** — drive 100k–1M+
   logical work items through a bounded materialized frontier, weighted-deficit
   fairness with zero starvation, opaque cursor split/merge, and Merkle-verified
   cold archives.
3. **Converge verifiably (`scope` + `criterion`)** — gate real-world mutations
   behind a pure, independent, mutant-calibrated criterion (`1..=32` attempts);
   failed attempts abort with **0 released mutations** and pass counterexamples
   forward.

Underneath those three pillars sits a formally verified soundness bedrock:
durable `StateRoot` CAS recovery, honest external effects (`unknown ->
reconcile` instead of blind retries), stale-worker execution fences, and 13
machine-checked Z3 SMT safety theorems.

> **Pre-1.0 developer preview:** single-domain durable execution, live
> evolution, bounded virtual scale, goal convergence, Z3 proofs, and four
> strongly typed SDKs (TypeScript, Python, Rust, Go) are implemented in this
> source tree, with no public release tag or package registry publication yet.
> Build from a checkout — see the [conformance status ladder](docs/conformance.md#status-ladder)
> and [roadmap](docs/roadmap.md) for exact gates.

---

## Try the 3 pillars in 60 seconds

No accounts, models, containers, or external databases needed:

```sh
git clone https://github.com/telic-framework/telic.git
cd telic
cargo build -p telic-cli

# 1. Live Evolution: upgrade future work v1 -> v2, keep history pinned, block unsafe widening v3
./target/debug/telic demo evolution

# 2. Bounded Scale: 100,000 virtual items behind a frontier of 8 with weighted fairness
./target/debug/telic demo scale

# 3. Goal Convergence: mutant-calibrated independent oracle gates mutating publish
./target/debug/telic demo convergence

# Soundness bedrock: honest effects (lost reply -> unknown -> reconcile)
./target/debug/telic demo effects
```

You can also scaffold and run a concise sugared `telic.yaml` anywhere:

```sh
./target/debug/telic init my-flow
./target/debug/telic apply my-flow/telic.yaml
./target/debug/telic inspect --store sqlite --path ./state.sqlite3
```

---

## Author a verifiable, evolvable Flow in 15 lines

Telic's Layer 3 ergonomic facade (`defineFlow`, `verifiedScope`, `LocalApp`,
`EffectProfiles`) runs plain functions in **TypeScript, Python, Rust, or Go**
directly against the Rust kernel — emitting byte-identical `telic.ir/1` Plans
and identical `PlanId` digests.

### TypeScript (`verifiedScope` + `LocalApp`)

```ts
import { defineFlow, EffectProfiles, LocalApp } from "./sdk/typescript/dist/src/index.js";

const release = defineFlow("verified_release")
  .verifiedScope("scope.verify", {
    maxAttempts: 3,
    contextBind: "attempt_ctx",
    body: (s) =>
      s
        .call("step.propose", "agent.propose", { kind: "binding", name: "attempt_ctx" }, "proposal")
        .effect("step.publish", "release.publish", EffectProfiles.onCommit(),
                { kind: "binding", name: "proposal" }, "primary")
        .result({ kind: "binding", name: "proposal" }),
    criterion: (c) =>
      c.call("step.check", "verifier.check", { kind: "input" }, "verdict")
       .result({ kind: "binding", name: "verdict" }),
    bind: "verified",
  })
  .finishBinding("verified");

const result = await app.run(release, {}); // Attempt 1 rejected (0 mutations) -> Attempt 2 verified & published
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

See [docs/sdks.md](docs/sdks.md) for Python, Rust, and Go examples, durable
SQLite runs (`app.runDurable`), and strict Layer 1/2 contracts.

---

## Four primitives

```text
Flow -> Run -> Result

Inside a Flow:  scope | call | effect | wait
```

| Primitive | Role |
| --- | --- |
| `scope` | Groups steps, holds `on_scope_commit` effects until commit, and optionally enforces a pure `criterion` + bounded `convergence` (`1..=32` attempts). |
| `call` | Repeatable computation pinned to its exact `PlanId` and occurrence binding. |
| `effect` | External action with an explicit policy (`onCommit`, `readOnly`, `requiresApproval`). Lost replies become `unknown` and reconcile instead of blindly resending. |
| `wait` | Durable suspension for an identified signal, timer, or human approval. |

---

## Learn at your own pace

- **Level 1 (5 min):** [Docs site](https://telic-seven.vercel.app/docs/quick-start) · [SDKs & LocalApp](docs/sdks.md) · [CLI & manifest reference](docs/cli-and-manifest-reference.md)
- **Level 2 (30 min):** [Live evolution](docs/live-evolution.md) · [Durable execution & virtual scale](docs/durable-execution.md) · [Culmination & `telic.yaml`](docs/culmination-and-manifest.md) · [Oracle calibration](docs/oracle-and-calibration.md)
- **Level 3 (Deep dive):** [Core concepts](docs/concepts.md) · [Architecture](docs/architecture.md) · [Formal verification (Z3)](docs/formal-verification.md) · [Semantic specification](docs/specification.md)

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
