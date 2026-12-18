# CLI and Manifest Reference

**Status:** `implemented` (verified against [`crates/telic-cli/src/main.rs`](../crates/telic-cli/src/main.rs), [`schemas/engine-protocol.schema.json`](../schemas/engine-protocol.schema.json), and [`schemas/manifest.schema.json`](../schemas/manifest.schema.json)).

## 1. `telic` CLI subcommands

Build the CLI binary from a source checkout:

```sh
cargo build -p telic-cli
```

The resulting binary (`./target/debug/telic`) exposes the following closed command set. Direct CLI subcommands exit with `0` on success, `1` when blocked by a `no-widening` or rollout gate policy (`telic evolve plan|relink|promote`), and `2` on usage, I/O, validation, or runtime errors.

### Getting started & inspection

| Command | Arguments | Purpose |
| --- | --- | --- |
| `telic --help` / `telic help` | *(none)* | Print categorized getting-started and engine-protocol help (exits `0`). |
| `telic demo` | `[evolution\|scale\|convergence\|effects] [--json]` | Run a 1-second zero-setup local demonstration of live evolution (`evolution`, default), bounded virtual scale (`scale`), oracle-gated goal convergence (`convergence`), or honest-effect reconciliation (`effects`, alias `crash-reconcile`). |
| `telic init` | `[dir] [--template yaml\|typescript\|python\|go\|rust] [--force]` | Scaffold a minimal, immediately runnable starter project (defaults to a self-contained sugared `telic.yaml`). Refuses to overwrite existing files unless `--force` is passed. |
| `telic inspect` | `[--store <sqlite\|dir\|sqlite:<path>\|dir:<path>>] [--path <path>] [--workspace <path>] [-C <dir>] [--run <run-id>] [--domain <domain>] [--json]` | Read-only inspection of persisted runs, occurrences, effects, and waits (auto-discovers store from workspace config when omitted). |
| `telic resume` | `--run <run-id> [manifest] [--workflow <name>] [--store sqlite:<path>] [--takeover] [--reconcile] [--owner <id>] [--lease-ms <ms>] [--json]` | Inspect or durably resume a persisted Run (handles `Completed`, `Ready`, `Waiting`, `Running` with explicit expiry-proven `--takeover`, and `Unknown` effects with explicit `--reconcile`). |
| `telic backlog` | `<run\|resume\|status> <backlog.yaml> [manifest] [--workflow <name>] [--store sqlite:<path>] [--takeover] [--reconcile] [--continue-on-error] [--json]` | Execute or idempotently resume a DAG backlog directly against durable SQLite `StateRoot` (`run:backlog:<backlog_id>:<task.id>`) with zero external state files. |
| `telic evolve` | `<plan\|diff\|status\|promote\|rollback\|publish\|register\|relink\|rollout\|observe\|gate\|pin\|restart> [options]` | First-class live evolution CLI over `DurableStoreControl::evolution` with read-only dry-run `no-widening` planning (`plan`/`diff`), Rainbow Deployment visibility (`status`), and safe rollout progression (`promote`/`rollback`). |

### Engine RPC transport

| Command | Purpose |
| --- | --- |
| `telic rpc` | Read one `telic.engine/1` request envelope from stdin and write one closed success or failure envelope to stdout. Used by all four official SDKs. |

### Plan, Resource, and command verification

| Command | Required arguments | Purpose |
| --- | --- | --- |
| `telic seal` | `--input <candidate.json>` | Validate and seal a `telic.ir/1` `PlanCandidate` into a canonical `SealedPlan` JSON document. |
| `telic verify` | `--plan <sealed-plan.json>` | Verify a `SealedPlan`'s schemas, structure, and content-addressed `plan_id`. |
| `telic run` | `--plan <sealed-plan.json> --input <input.json> --plugin-target <target.json> --run-id <id>` | Execute a `SealedPlan` in embedded mode against an admitted `EnginePluginTarget`. |
| `telic resource seal` | `--input <candidate.json>` | Validate and seal a `telic.resource/1` `ResourceCandidate` into a `ResourceHandle`. |
| `telic wait-activation verify` | `--input <activation.json>` | Verify a `telic.wait-activation/1` delivery record. |
| `telic durable-command verify` | `--input <command.json>` | Verify a `telic.durable-control/1` command wire document. |
| `telic evolution-command verify` | `--input <command.json>` | Verify a `telic.evolution-control/1` command wire document. |
| `telic live-evolution-command verify` | `--input <command.json>` | Verify a `telic.live-evolution-control/1` command wire document. |

### Declarative manifests and built-in subprocess plugins

| Command | Arguments | Purpose |
| --- | --- | --- |
| `telic manifest compile` | `[path] [--workflow <name>] [--package-dir <dir>]... [--workspace <path>] [-C <dir>]` | Resolve workspace defaults and `imports`, lint `Scope.criterion` envelopes, lift inline criteria, seal the `telic.ir/1` `SealedPlan`, and print canonical JSON `{ binding_digest, imports, plan_id, sealed_plan }`. |
| `telic apply` | `[path] [--workflow <name>] [--backlog <file>] [--package-dir <dir>]... [--input <json-or-file>] [--store <memory\|sqlite:path>] [--run-id <id>] [--workspace <path>] [-C <dir>]` | Compile the manifest (or run a durable multi-task `--backlog`), execute pre-run `calibration_mutants`, run in `embedded` or `durable` mode with co-located `SqliteClock`, check `policy.min_reach`, and print canonical `telic.apply-report/1` JSON. |
| `telic plugin-serve` | `<oracle\|command-oracle\|worktree-agent\|cli-agent> [options]` | Serve one `telic.plugin/1` request over stdin/stdout for `OraclePlugin` (including 4-state `command-oracle` calibration via `--gate-argv`, `--mutants-file`, `--repo-root`) or `WorktreeCodingAgentPlugin` (`cli-agent` via direct `--exec-argv`, `--prompt-mode stdin\|file\|arg`, `--timeout-ms`). |

## 2. `telic.engine/1` RPC protocol summary

Schema authority: [`schemas/engine-protocol.schema.json`](../schemas/engine-protocol.schema.json).

### Request envelope

```json
{
  "engine_protocol": "telic.engine/1",
  "request": { "type": "<variant>", "...": "..." }
}
```

### Closed request / response variants

| `request.type` | `response.type` | Authority / side-effect class |
| --- | --- | --- |
| `seal` | `sealed` | Pure sealing (`PlanCandidate` -> `SealedPlan`) |
| `verify` | `verified` | Pure verification of a `SealedPlan` |
| `seal_resource` | `sealed_resource` | Pure sealing (`ResourceCandidate` -> `ResourceHandle`) |
| `verify_wait_activation` | `verified_wait_activation` | Pure wire verification |
| `verify_durable_command` | `verified_durable_command` | Pure wire verification |
| `verify_evolution_command` | `verified_evolution_command` | Pure wire verification |
| `verify_live_evolution_command` | `verified_live_evolution_command` | Pure wire verification |
| `observe_clock` | `clock_observed` | Advances per-scope logical Clock ledger |
| `run` | `execution_boundary` | Embedded execution against a pinned `EnginePluginTarget` |
| `execute_durable` | `durable_executed` | Stateful durable Run query or mutation (`DurableResponse`) |
| `execute_live_evolution` | `live_evolution_executed` | Stateful template-scoped live evolution (`EvolutionCommit`) |

### Response envelopes and wire bounds

- **Success envelope:** `{ "engine_protocol": "telic.engine/1", "ok": true, "request": <exact accepted inner request>, "response": <closed EngineResponse> }`.
- **Failure envelope:** `{ "engine_protocol": "telic.engine/1", "ok": false, "failure": <EngineFailure> }` (no `request` field).
- **Exact byte bounds:**
  - Compact UTF-8 request envelope: **67,108,864 bytes (64 MiB)**.
  - Normalized inner request echo (checked before dispatch): **67,108,816 bytes (`64 MiB - 48 bytes`)**.
  - Compact success response payload: **67,108,864 bytes (64 MiB)**.
  - Complete response envelope: **134,217,760 bytes (`128 MiB + 32 bytes`)**.
  - Diagnostic stderr: independent **1,048,576 bytes (1 MiB)**.

## 3. `telic.manifest/1` schema reference

Schema authority: [`schemas/manifest.schema.json`](../schemas/manifest.schema.json) (`additionalProperties: false` everywhere).

### Authoring sugar (`desugar_manifest_value`)

Before deserializing a `telic.yaml` / `telic.json` manifest into canonical `telic.manifest/1`, `telic-manifest` runs a deterministic, lossless desugaring pass (`crates/telic-manifest/src/sugar.rs`) that produces byte-identical `PlanCandidate` JSON and the exact same `PlanId` as verbose manifests:

- **Defaults:** omitted `bindings` defaults to `{ providers: [] }`; omitted `policy` defaults to `{}`; omitted `input_schema`/`output_schema` on components, effects, and definitions default to `{ type: "object" }`; omitted `output_artifact_kind` on components defaults to `telic.component-output/1`; omitted `requirements`/`properties` default to `{}`; omitted provider `implementation_id` defaults to `provider_id` and `revision` defaults to `"1"`.
- **Effect profile presets:** `effect.profile` accepts either the full 5-field object or one of `"read_only"`, `"on_commit"` (`"mutating_on_commit"`), `"on_commit_irreversible"`, or `"requires_approval"` (`"explicit"`). Unknown preset strings fail closed.
- **Expression shorthands:** in `step.input`, `region.result`, and `criterion.result`, `"$input"` expands to `{ kind: "input" }`, `"$<name>"` expands to `{ kind: "binding", name: "<name>" }`, `"$$..."` expands to a literal string starting with `"$"`, plain objects without `"kind"` expand to `{ kind: "object", fields: ... }`, arrays expand to `{ kind: "array", items: ... }`, and scalars expand to `{ kind: "literal", value: ... }`. Canonical `{ kind: ... }` expressions pass through unchanged.

### Top-level structure

```yaml
manifest_version: "telic.manifest/1"
name: "<semantic-id>"
imports:            # optional array of SemVer package selectors, e.g. "telic/oracle@1"
  - "telic/oracle@1"
flow:               # required
  entry: "<definition-id>"
  components: []    # optional local ComponentContract[]
  effects: []       # optional local EffectContract[]
  definitions: []   # required ManifestDefinition[]
  metadata: {}      # optional map<string, string>
bindings:           # required
  providers: []     # ProviderBinding[]
policy:             # required
  mode: embedded    # "embedded" (default) | "durable"
```

### Step operations (`flow.definitions[].body.steps[]`)

Each step declares a stable site `id` plus `op`:

- `op: call` — `{ component, input, bind? }`
- `op: invoke` — `{ definition, input, bind? }`
- `op: wait` — `{ wait: WaitSpec, bind? }`
- `op: effect` — `{ effect, input, occurrence, bind? }`
- `op: scope` — `{ body, convergence?, criterion?, bind? }`
  - `convergence`: `{ max_attempts: 1..=32, context_bind? }` (requires `criterion`)
  - `criterion`: either `{ definition, independent_binding? }` or inline `{ steps, result, independent_binding?, input_schema?, output_schema? }` (deterministically lifted into `<scope_site_id>.criterion`). Inside a `Scope.criterion`, `$input` is already the scope envelope `{ input, candidate, attempt }`; pass `scope_envelope: $input` (rather than `candidate: $input`) to command-gate components to avoid double-nesting `candidate.candidate`.

### Workspace auto-discovery (`telic.workspace.*` / `telic/workspace.*`)

When manifest, workflow, package directory, or store flags are omitted on `telic apply`, `telic manifest compile`, `telic inspect`, `telic resume`, `telic backlog`, or `telic evolve`, Telic walks upward from the starting directory (CWD or `-C`/`--chdir`) and stops at the nearest `.git` boundary (file or directory). In each directory it checks `telic.workspace.yaml`, `telic.workspace.yml`, `telic.workspace.json`, `telic/workspace.yaml`, and `telic/workspace.json` (failing closed if more than one exists in the same directory), and merges an optional gitignored `.telic/config.local.{yaml,json}` override. Precedence is strictly `CLI flags > TELIC_* env > .telic/config.local.* > repo workspace file > manifest policy`.

### Provider bindings (`bindings.providers[]`)

| Field | Required | Notes |
| --- | --- | --- |
| `provider_id` | Yes | Stable provider identity within this binding context |
| `implementation_id` | Yes | Concrete implementation identity (checked against `Describe` for subprocess providers and for `independent_binding` disjointness) |
| `revision` | Yes | Immutable implementation revision |
| `builtin` | Mutually exclusive with `command` | Built-in `telic apply` provider kind: `oracle`, `coding_agent`, `self_hosting`, or `state_machine` |
| `command` | Mutually exclusive with `builtin` | Non-empty argv array for an external `telic.plugin/1` subprocess |
| `cwd` | No | Working directory for subprocess (relative paths resolve from manifest directory) |
| `env` | No | Extra string environment variables |
| `timeout_ms` | No | Positive per-request timeout in ms (default `60000`) |
| `components` / `effects` | No | Operation IDs supplied by this provider |
| `can_reconcile` | No | Boolean (default `true`) |
| `properties` | No | Exact string requirements map matched against contracts |

### Policy (`policy`)

| Field | Default | Meaning |
| --- | --- | --- |
| `mode` | `"embedded"` | `"embedded"` or `"durable"` (overridden to durable when `--store` or `policy.store` is set) |
| `store` | omitted | `"memory"` or `"sqlite:<path>"` |
| `oracle_driver` | omitted | Built-in or subprocess Oracle driver ID (defaults to `"oracle.state_machine"` for built-in calibration) |
| `seed` | `0x54454c494301` | Deterministic `SplitMix64` PRNG seed (`>= 0`) |
| `cases` | `24` | Number of generated histories (`>= 1`) |
| `max_steps` | `12` | Max steps per generated history (`>= 1`) |
| `min_reach` | `[]` | State tags that must be observed at least once |
| `calibration_mutants` | `[]` | Mutant IDs that must all be killed before `Scope.body` runs |

## 4. `telic.package/1` reusable package format

Reusable packages (such as [`packages/oracle/package.telic.yaml`](../packages/oracle/package.telic.yaml) and [`packages/coding-agent/package.telic.yaml`](../packages/coding-agent/package.telic.yaml)) declare:

- `package_version`: `"telic.package/1"`
- `package_id`: `"<scope>/<name>@<major>.<minor>.<patch>"`
- `exports`: `{ components, effects, definitions, default_providers }`

## 5. `telic.apply-report/1` output reference

`telic apply` always prints one canonical JSON report:

| Field | Type | Description |
| --- | --- | --- |
| `report_version` | `"telic.apply-report/1"` | Frozen report version domain |
| `plan_id` | `sha256:...` | Sealed Plan identity |
| `run_id` | string | Executed Run identity (`--run-id` or `run:manifest:<name>`) |
| `outcome` | enum | `"completed"`, `"calibration_failed"`, `"min_reach_failed"`, `"inconclusive"`, or `"failed"` |
| `calibration_mutants_killed` | `string[]` | Mutants killed during the pre-run calibration gate |
| `calibration_mutants_survived` | `string[]` | Mutants that survived calibration (non-empty triggers `calibration_failed` with `attempts: 0`) |
| `reached_states` | `string[]` | Distinct state tags observed across the run |
| `attempts` | integer (`>= 0`) | Number of scope convergence attempts executed |
| `witness` | `CulminationWitness \| null` | Admitted culmination witness if committed |
| `result` | JSON value | Final Run result payload if completed |
| `error` | `string \| null` | Diagnostic error message when `outcome != "completed"` |

## Related Documents

- [Culmination and `telic.yaml`](culmination-and-manifest.md) — Conceptual walkthrough of scopes, convergence, and manifests.
- [Oracle verification and calibration](oracle-and-calibration.md) — Deep dive into `min_reach` and `calibration_mutants`.
- [Version contracts and compatibility](version-contracts.md) — Complete version-domain authority and schema registry.
