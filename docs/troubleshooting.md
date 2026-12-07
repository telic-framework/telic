# Troubleshooting and Diagnostics

**Status:** `implemented` (error categories, phases, retry dispositions, and `telic apply` outcomes verified against [`crates/telic-runtime/src/protocol.rs`](../crates/telic-runtime/src/protocol.rs), [`crates/telic-cli/src/main.rs`](../crates/telic-cli/src/main.rs), and [`crates/telic-manifest/src/runner.rs`](../crates/telic-manifest/src/runner.rs)).

Telic never asks callers to parse stderr strings or guess whether a failed request can be retried safely. Every `telic.engine/1` failure returns a closed `EngineFailure` object with `category`, `phase`, `code`, `message`, optional `issues` (1..=100 structured items carrying `path` and `schema_path`), and an explicit `retry_disposition`.

## 1. Decision flow: how to act on an `EngineFailure`

```mermaid
flowchart TB
    err["EngineFailure received<br/>(inspect retry_disposition first)"]
    never["never<br/>Do not retry unchanged; change Plan/policy/authority"]
    correct["correct_and_retry<br/>Fix input, schema, config, or bounds -> submit new request"]
    refresh["refresh_and_retry<br/>Re-read current revision / Clock ref / fence -> retry same intent"]
    same["retry_same_request<br/>Safe to replay exact request + exact ID after substrate recovers"]
    rec["reconcile<br/>STOP! World may have changed.<br/>Reopen authority and run Reconcile / exact receipt lookup"]

    err --> never
    err --> correct
    err --> refresh
    err --> same
    err --> rec
```

## 2. Closed `EngineFailureCategory` reference

| `category` | Typical `phase` | Meaning & immediate action |
| --- | --- | --- |
| `validation` | `decode_request`, `validate_request`, `seal_plan`, `observe_clock` | Malformed wire JSON (duplicate keys, unsafe integer outside ±`9007199254740991`, nesting > 128, unknown field, invalid `run_id`, zero timeout, missing Clock target). Fix the request (`correct_and_retry`). |
| `contract_violation` | `seal_plan`, `execute_plan`, `plugin_call`, `effect_prepare` | Input, output, or schema violated a Draft 2020-12 contract. Inspect `contract`, `contract_side` (`schema`/`input`/`output`), `path`, and `issues[].schema_path`. Invalid inputs never call plugins; invalid outputs never commit an occurrence or Result Artifact. |
| `admission_denied` | `execute_durable`, `execute_live_evolution`, `plugin_describe` | Policy, capability, authority, or transition law rejected the call (e.g. impure `Scope.criterion`, overlapping `independent_binding` providers, missing `CulminationWitness`, widening `latest_compatible` module, non-quiescent migration source). |
| `conflict` | `execute_durable`, `execute_live_evolution` | Semantic ID reuse with different payload, stale CAS revision/fence, unexpired execution claim owned by another worker, or duplicate `activation_id` with mismatched targets. Refresh revision/fence (`refresh_and_retry`) or investigate conflicting writer (`never`). |
| `not_found` | `execute_durable`, `execute_live_evolution` | Referenced Run, Plan, Artifact, Wait, Effect intent, or template does not exist. |
| `expected_plugin_failure` | `plugin_call` | Provider returned a declared `expected_failure` variant (application-level rejection, not a crash). Handled as a closed `ExpectedFailure` occurrence outcome. |
| `plugin_defect` | `plugin_describe`, `plugin_call`, `effect_prepare`, `effect_dispatch`, `effect_reconcile` | Provider violated `telic.plugin/1` (bad JSON, unknown fields, wrong `plugin_version`, mismatched `implementation_id`/`revision`, missing `attempt` echo, message > 8 MiB, unexpected non-zero exit). Fix the plugin binary before retrying. |
| `substrate_failure` | `execute_durable`, `observe_clock`, `transport` | Underlying SQLite, directory filesystem, OS spawn, or I/O error before mutation certainty. Recover substrate, then follow `retry_disposition`. |
| `cancelled` | `transport`, `execute_*` | Caller-owned `EngineCancellation` fired. If cancellation won *before* process launch, no mutation started; if *after* a mutating request began, treat world outcome as unknown and reconcile. |
| `timed_out` | `transport`, `plugin_call`, `effect_dispatch` | Explicit deadline elapsed. On read-only requests you may retry; on mutating requests/effects, reconcile rather than re-sending a fresh intent. |
| `transport_failure` | `transport`, `encode_response` | Engine binary missing, crashed without a valid failure envelope, stdout > `128 MiB + 32 B`, stderr > `1 MiB`, or broken pipe. Never infer retry safety from a missing response after mutation started. |
| `unknown_world_outcome` | `transport`, `effect_dispatch`, `execute_durable`, `execute_live_evolution` | **Mandatory `reconcile`:** a mutating request or effect may have committed or changed the external world, but the response was lost, truncated, timed out, or failed request-echo verification. |

## 3. Common scenarios and exact fixes

### Scenario A: `unknown_world_outcome` with `retry_disposition: "reconcile"`

- **Cause:** A timeout, cancellation, broken pipe, oversized response (`engine_response_too_large`), `CommitOutcomeUnknown`, or request-echo mismatch occurred after a mutating `execute_durable`, `execute_live_evolution`, or `dispatch_effect` began.
- **Never do:** Do **not** generate a new `run_id`, new `command_id`, or new `intent_id` and re-run the side effect.
- **What to do:**
  1. For a durable command (`start`, `evolve`, `signal`, `cancel`): reopen the store and inspect `run_current` / `run_effect_page` / `run_item`, or replay the **identical** `command_id` and payload to observe the original durable receipt.
  2. For an `Unknown` Effect: query the external provider ledger using the original `intent_id` and `telic.effect-provider-attempt/1`, then submit `resolve_effect` (`Reconcile`) with `resolved_applied` or `resolved_not_applied` under the exact historical `execution_binding` and `occurrence_binding`.

### Scenario B: `unsupported_store_generation` on open

- **Cause:** Opening a predecessor physical store (`state.json`, `telic_state`, old `/4` or `/5` directory/SQLite stores, or old HTTP/timer activation schemas) with a `/1` binary.
- **Fix:** Official `/1` adapters fail closed with zero legacy reader or in-place upgrader. Drain retained state and recreate a fresh authority following the matching runbook in [`docs/migrations/README.md`](migrations/README.md).

### Scenario C: `Run` is stuck `Running` after a worker crashed

- **Cause:** The crashed worker still holds an active `ContinuationExecutionClaim`. Passing the logical TTL does **not** automatically clear the claim.
- **Fix:**
  1. Read `run_current(run_id, null)` to inspect the current `execution_claim` and `fence`.
  2. Call `observe_clock(run_id)` to obtain a fresh current-head `ClockObservationRef` past the claim's logical expiry.
  3. Call `takeover(run_id, expected_fence, new_claim)` explicitly. Any late write from the dead worker's old fence is rejected.

### Scenario D: `paged_scope_required` (`PagedScopeRequired`)

- **Cause:** A multi-command composite Scope closure exceeded the bounded inline membership/order proof limit. Telic refuses to silently widen the transaction's read budget.
- **Fix:** Execute the large Scope closure as a standalone paged transition rather than bundling it inside a multi-command composite batch.

### Scenario E: `telic apply` exits non-zero (`calibration_failed`, `min_reach_failed`, `inconclusive`, `failed`)

Inspect the printed `telic.apply-report/1` JSON fields directly:

| `ApplyReport.outcome` | Meaning | How to resolve |
| --- | --- | --- |
| `calibration_failed` (`attempts: 0`) | One or more mutants in `policy.calibration_mutants` survived against the Oracle's reference candidate before `Scope.body` ran. | Inspect `calibration_mutants_survived`. Strengthen the Oracle's `OracleLaw`s, increase `policy.cases` / `policy.max_steps`, or verify your external `oracle.calibrate` subprocess returns exact `{ killed, survived }` partitioning `policy.calibration_mutants` with zero duplicates or overlap. |
| `min_reach_failed` | All laws passed, but one or more tags in `policy.min_reach` were never observed. | Compare `policy.min_reach` against `reached_states` in the report. Improve the Oracle's `generate_step` distribution or increase `cases`/`max_steps` so every critical state is actually exercised. |
| `inconclusive` | `Scope.criterion` returned `CriterionVerdict::Inconclusive { code, reason }` (e.g., unknown `oracle_driver`, command-gate timeout, missing executable, or `min_reach_not_satisfied`). | Inspect `error` and `witness`/verdict diagnostics; fix the verifier environment or `command` argv. |
| `failed` | Scope exhausted `convergence.max_attempts` (`CulminationUnconverged`) or encountered a runtime/provider error. | Inspect `attempts` and prior counterexamples; increase repair fidelity in `Scope.body` or adjust `max_attempts` (`1..=32`). Zero `on_scope_commit` mutations were released. |

### Scenario F: SDK rejects Engine response or `Describe` fails on subprocess plugin

- **Version mismatch:** Verify `telic` CLI and the SDK (Rust/TypeScript/Python/Go) were built from the **exact same source checkout**. Never mix `0.2.0` published packages with the `/1` source tree.
- **Subprocess `Describe` mismatch:** Confirm `telic.plugin/1` `Describe` returns exact `"plugin_version": "telic.plugin/1"`, matching `implementation_id`, and exact per-operation `implementation_revision` matching your `telic.yaml` `bindings.providers[]` or `EngineProcessConfig`.
- **Stdout contamination:** Plugins and `telic rpc` must write **only** canonical JSON to stdout; send all logs to stderr (within the 1 MiB diagnostic limit).

## Where to read next

- Review exact `telic.engine/1` wire bounds and commands in [CLI and manifest reference](cli-and-manifest-reference.md).
- Understand durable recovery and fences in [Durable execution and crash recovery](durable-execution.md).
- Run focused fault suites in [Testing and verification](testing.md).
