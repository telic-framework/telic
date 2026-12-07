# Building and Binding Plugins

**Status:** `implemented` (`telic.plugin/1` wire contract in `crates/telic-runtime`, `schemas/plugin-protocol.schema.json`, `plugins/executor-process`, `telic plugin-serve`, and `crates/telic-manifest/src/subprocess.rs`).

Telic Plans name abstract component and effect IDs — never binaries, URLs, credentials, or vendors. Concrete execution happens behind plugins implementing `PluginHost` in-process or speaking **`telic.plugin/1`** over stdin/stdout as an external OS subprocess.

## 1. The `telic.plugin/1` wire contract

Every subprocess invocation exchanges **one canonical JSON request on stdin** and **one canonical JSON response on stdout**, bounded to **8 MiB** (`MAX_PLUGIN_MESSAGE_BYTES`) per message. Both requests and responses use strict JSON (`deny_unknown_fields`, unique keys, finite numbers, exact 53-bit integers, max nesting depth 128).

```mermaid
sequenceDiagram
    participant R as Telic Runtime / Executor
    participant P as External Plugin (telic.plugin/1)

    R->>P: {"type":"describe"}
    P-->>R: {"type":"manifest", plugin_version, implementation_id, ops}
    Note over R: Verify pinned implementation_id & revision before I/O
    R->>P: {"type":"call", component, input}
    P-->>R: {"type":"call_result", value} | {"type":"expected_failure", error}
    R->>P: {"type":"prepare_effect", operation, intent_id, input}
    P-->>R: {"type":"prepared"}
    Note over R: Scope commits -> release authorized
    R->>P: {"type":"dispatch_effect", operation, intent_id, attempt, input}
    P-->>R: {"type":"effect_result", attempt, outcome: "applied"|"not_applied"|"unknown", value}
    Note over R,P: On timeout / lost ack / "unknown" -> never redispatch fresh intent
    R->>P: {"type":"reconcile_effect", intent_id, attempt, decision: "observe", ...}
    P-->>R: {"type":"reconciliation_result", attempt, resolution, value}
```

### Requests

| `type` | Required fields | Purpose |
| --- | --- | --- |
| `"describe"` | *(none)* | Advertise plugin version, `implementation_id`, and exact per-operation revisions before execution |
| `"call"` | `component`, `input` | Execute an abstract component computation |
| `"prepare_effect"` | `operation`, `intent_id`, `input` | Stage/validate an effect intent before release authorization |
| `"dispatch_effect"` | `operation`, `intent_id`, `attempt`, `input` | Dispatch an authorized effect under a fenced `telic.effect-provider-attempt/1` |
| `"reconcile_effect"` | `operation`, `intent_id`, `attempt`, `decision`, `resolution_value`, `input` | Settle an `Unknown` effect (`decision`: `"observe"`, `"resolve_applied"`, or `"resolve_not_applied"`) |

### Responses

| `type` | Required fields | Meaning |
| --- | --- | --- |
| `"manifest"` | `manifest: { plugin_version: "telic.plugin/1", implementation_id, components, effects }` | Response to `describe`; each component/effect maps to `{ implementation_revision }` |
| `"call_result"` | `value` | Successful component output (validated by the Engine against `output_schema` before canonical storage under `output_artifact_kind`) |
| `"expected_failure"` | `error: { code, message, retryable?, details? }` | Declared application-level failure — distinct from an unclassified process crash or protocol defect |
| `"prepared"` | *(none)* | Effect prepared without external dispatch |
| `"effect_result"` | `attempt`, `outcome`, `value` | Response to `dispatch_effect` (`outcome`: `"applied"` with result `value`, or `"not_applied"` / `"unknown"` with `value: null`) |
| `"reconciliation_result"` | `attempt`, `resolution`, `value` | Response to `reconcile_effect` (`resolution`: `"resolved_applied"` with `value`, or `"resolved_not_applied"` / `"still_unknown"` with `value: null`) |

### Mandatory provider invariants

1. **Echo the exact `attempt` token:** Every `dispatch_effect` and `reconcile_effect` request carries `attempt: { attempt_version: "telic.effect-provider-attempt/1", attempt_id, claim_owner, claim_epoch }`. Your plugin **must** echo that identical `attempt` object back in `effect_result` and `reconciliation_result`.
2. **Use `intent_id` as the idempotency & reconciliation key:** Persist a provider-side durable ledger keyed by `intent_id` (and `attempt_id`) so `reconcile_effect` (`decision: "observe"`) can truthfully answer `resolved_applied` vs. `resolved_not_applied` instead of guessing or repeating a side effect.
3. **Separate expected failures from defects:** Return `{ "type": "expected_failure", "error": { "code": "...", "message": "..." } }` for domain rejections (validation error, insufficient funds, rejected policy). Non-zero exit codes, invalid JSON, stdout overflow, or timeouts are classified as provider defects or `unknown` world outcomes.
4. **Never leak secrets into canonical outputs:** Credentials belong in explicit process environment configuration, never in returned values, Resource Handles, or diagnostics.

## 2. Minimal `Describe` and `Call` exchange

Request on stdin:

```json
{"type":"describe"}
```

Response on stdout:

```json
{
  "type": "manifest",
  "manifest": {
    "plugin_version": "telic.plugin/1",
    "implementation_id": "example.my-plugin",
    "components": {
      "example.echo": { "implementation_revision": "my-plugin-v1" }
    },
    "effects": {}
  }
}
```

Component call request on stdin:

```json
{"type":"call","component":"example.echo","input":{"message":"hello"}}
```

Response on stdout:

```json
{"type":"call_result","value":{"echo":"hello"}}
```

## 3. Built-in stdio plugin server (`telic plugin-serve`)

For Rust plugins implementing `telic_runtime::PluginHost`, `telic_oracle::serve_plugin_host_stdio(&mut plugin)` handles the complete bounded 8 MiB stdin/stdout `telic.plugin/1` loop.

The `telic` CLI also ships two ready-to-run subprocess plugins for testing and self-hosting workflows:

```sh
# Serve the reference Oracle verifier over stdin/stdout
./target/debug/telic plugin-serve oracle \
  --implementation-id telic.plugin.oracle-runner \
  --revision oracle-runner-v1

# Serve the detached Git-worktree coding agent over stdin/stdout
./target/debug/telic plugin-serve worktree-agent \
  --implementation-id telic.plugin.worktree-coding-agent \
  --revision worktree-coding-agent-v1
```

You can smoke-test any `telic.plugin/1` binary directly from the shell:

```sh
printf '{"type":"describe"}' | ./target/debug/telic plugin-serve oracle
```

## 4. Binding an external plugin

### Option A: In `telic.yaml` (`telic.manifest/1`)

In `bindings.providers`, set `command` (mutually exclusive with `builtin`), plus optional `cwd`, `env`, and `timeout_ms` (default `60_000`). When `independent_binding: true` is set on a `Scope.criterion`, give body and criterion providers distinct `provider_id` and `implementation_id` values:

```yaml
bindings:
  providers:
    - provider_id: worktree-agent
      implementation_id: telic.plugin.worktree-coding-agent
      revision: worktree-coding-agent-v1
      command:
        - telic
        - plugin-serve
        - worktree-agent
        - --implementation-id
        - telic.plugin.worktree-coding-agent
        - --revision
        - worktree-coding-agent-v1
      timeout_ms: 30000
      components:
        - coding_agent.propose_patch
      effects:
        - workspace.apply_patch
      can_reconcile: true
      properties: {}

    - provider_id: oracle-runner
      implementation_id: telic.plugin.oracle-runner
      revision: oracle-runner-v1
      command:
        - telic
        - plugin-serve
        - oracle
        - --implementation-id
        - telic.plugin.oracle-runner
        - --revision
        - oracle-runner-v1
      timeout_ms: 30000
      components:
        - oracle.verify
        - oracle.verify_command
        - oracle.calibrate
      effects: []
      can_reconcile: false
      properties: {}
```

When `command[0]` is `"telic"`, `crates/telic-manifest` resolves it to the currently running `telic` executable; relative `cwd` paths resolve against the manifest directory.

### Option B: In SDKs (`EngineProcessConfig`)

When calling `CliEngine` or `DurableEngine` from Rust, TypeScript, Python, or Go, supply a complete closed `EngineProcessConfig` (validated against [`schemas/engine-protocol.schema.json`](../schemas/engine-protocol.schema.json)):

- `executable`: absolute path starting with `/` (Unix; the official process executor rejects non-Unix platforms).
- `arguments`: explicit `string[]` argv.
- `environment`: explicit `Record<string, string>` (ambient environment is cleared).
- `working_directory`: explicit absolute path or `null`.
- `runtime_closure`: map of immutable runtime dependency digests (`sha256:...`) covering interpreters, shared libraries, or sidecars that affect execution meaning.
- `timeout_ms`, `message_limit`, `closure_limit`: explicit positive integer bounds.

The official process executor (`plugins/executor-process`) captures its executable closure, launches a fresh private copy per occurrence, drains pipes concurrently within bounds, and uses Unix process groups for timeout cleanup. It is **not** an untrusted-code sandbox.

## 5. Testing your plugin

Before binding a plugin in production-like workflows, verify:

1. `Describe` advertises exact `telic.plugin/1`, `implementation_id`, and per-operation `implementation_revision`.
2. Invalid inputs or unknown operations fail cleanly without corrupting stdout.
3. Repeated `dispatch_effect` / `reconcile_effect` with the same `intent_id` never executes a side effect twice and echoes `telic.effect-provider-attempt/1` verbatim.
4. For `oracle.calibrate` subprocesses, `{ killed, survived }` partitions `policy.calibration_mutants` with zero duplicates and zero overlap (see [Oracle verification and calibration](oracle-and-calibration.md#5-pre-run-calibration-mutant-gate-policycalibration_mutants)).

## Where to read next

- Inspect the complete adapter catalog in [Official plugins](plugins.md).
- Study a working two-subprocess workflow in [Live worktree self-hosting](../examples/live-worktree-self-hosting/README.md).
- Check the frozen wire schema in [`schemas/plugin-protocol.schema.json`](../schemas/plugin-protocol.schema.json).
