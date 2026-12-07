# Operations and Single-Domain Setup

**Status:** `partial` (unreleased source candidate — no release tag, published package, operator migration, or production deployment exists yet. This guide documents how to assemble, operate, compact, and observe a single-domain Telic authority built from a source checkout).

Telic's current candidate targets **one single-domain durable authority** on trusted infrastructure. Distributed consensus, cross-replica failover, and untrusted-code isolation remain separate `proposed` profiles (see [Conformance and status](conformance.md)).

## 1. Single-domain runtime topology

```mermaid
flowchart TB
    apps["SDK Clients / CLI<br/>Rust · TypeScript · Python · Go · telic apply"]
    engine["Telic Engine Boundary<br/>telic rpc (telic.engine/1) or embedded telic-durable"]
    store[("Durable Store<br/>SQLite WAL+FULL (telic.sqlite-store/1)<br/>or DirectoryStore (telic.directory-store/1)")]
    clock[("Logical Clock Ledger<br/>telic-clock-system (SQLite WAL+FULL)")]
    res[("Resource Store<br/>telic-resource-fs or telic-resource-object-store")]
    act["Activation Drivers<br/>telic-activation-http (signals) · telic-activation-timer (timers)"]
    exec["Process Executor<br/>telic-executor-process (Unix PGID, cleared env)"]
    otel["Observability<br/>telic-observability-otel (caller-composed OTLP)"]

    apps --> engine
    engine <-->|"small-head CAS"| store
    engine <-->|"issued Clock ref"| clock
    engine <-->|"verified bytes/manifests"| res
    act -->|"identified WaitActivation CAS"| store
    engine -->|"telic.plugin/1 (8 MiB)"| exec
    engine -.->|"non-authoritative spans"| otel
```

## 2. Choosing and configuring durable storage

Telic ships two official durable stores (plus an in-memory reference store for deterministic tests). Both store immutable authenticated `StateRoot` map/log objects and advance one small CAS head:

| Adapter | Selector | Underlying guarantees | Best fit |
| --- | --- | --- | --- |
| **SQLite store** (`telic-store-sqlite`) | `telic.sqlite-store/1` | Immediate transactions, WAL journal mode, `synchronous=FULL`, zero busy timeout (surfaces contention immediately), snapshot-pinned bounded reopen/lookup/GC, read-only query openers | Default single-node durability with compact single-file inspection and low operational overhead |
| **Directory store** (`telic-directory-store`) | `telic.directory-store/1` | Immutable content-addressed object files, `fs4` non-blocking writer exclusion, `fsync` + atomic head replacement, bounded active-state reopen | Filesystem-native deployments where immutable object inspection and atomic directory semantics are preferred |

### Storage invariants operators must respect

- **Exact physical generations only:** Pre-`StateRoot` `state.json`, `telic_state`, or predecessor physical generations fail closed with `unsupported_store_generation`. Never point a newer binary at an unmigrated predecessor store expecting in-place repair; drain and recreate under the registered [migration runbooks](migrations/README.md).
- **Non-blocking contention:** Official adapters use zero busy timeouts and non-blocking writer claims by design so contention surfaces immediately as a structured conflict rather than hanging workers indefinitely.
- **No external writes to store internals:** Treat store files/tables as coordinator-owned authority. Use the read-only query APIs (`run_index_page`, `run_current`, child pages, `run_item`) or `load_full_audit` rather than editing rows or files directly.

## 3. Logical Clock persistence (`telic-clock-system`)

Every mutating execution claim (`start`, `resume`, `takeover`, `release`) requires an issued `telic.clock-observation/1` receipt from a persistence-backed Clock authority:

- `telic-clock-system` backs per-scope monotonic counters with SQLite (`WAL` + `synchronous=FULL` readback verified before open returns, zero busy timeout).
- Values advance strictly monotonically even across process restarts and backward OS wall-clock jumps.
- Keep the Clock SQLite database on durable local storage with the same durability tier as your `DurableStore`, and pin its exact `source_id` and `source_generation` in every SDK `sqliteClock` target.

## 4. Signal and timer activation drivers

External signals and logical timers belong behind `WaitSourceDriver` adapters rather than ad-hoc worker wake-ups:

- **HTTP signals (`telic-activation-http`):** Axum + SQLite spool (`telic.activation-http-spool/1`) with selection-aware partial indexes, strict request-digest verification, caller-injected authorization, and HTTP acknowledgment only **after** the durable activation CAS commits.
- **Logical timers (`telic-activation-timer`):** SQLite schedule store (`telic.activation-timer-store/1`) with injected clock, selection-required acknowledgment, and exact redelivery across restart until acknowledged.
- Both drivers reject predecessor physical generations without legacy importers.

## 5. Process executor and Resource boundaries

- **Process execution (`telic-executor-process`):** Captures its executable closure, rematerializes a private copy per occurrence, clears ambient environment variables, enforces explicit `arguments`, `environment`, `runtime_closure`, `timeout_ms`, `message_limit` (8 MiB for ordinary `telic.plugin/1`, 16 MiB for `telic.evolution-plugin/1`), and `closure_limit`, and reaps descendant trees via Unix process groups. **Non-Unix platforms are rejected, and this executor is not an untrusted-code sandbox.**
- **Cross-Run Resources (`telic-resource-fs`, `telic-resource-object-store`):** Pin immutable content digests and verified manifests; keep signed URLs, access grants, and credentials exclusively in call-time resolver configuration, never inside `telic.resource/1` descriptors or Artifacts.

## 6. Offline history compaction and cold reclamation

Telic separates **semantic history compaction** from **physical cold reclamation** (both are explicit Rust maintenance operations on `DurableStoreControl`, not implicit background threads):

1. **Compact causally closed Event prefixes:** Call `DurableStoreControl::compact_machine_history(HistoryCompactionRequest)` targeting an exact source revision and prefix cut. Core prepares an authenticated base projection while retaining the complete suffix, all-ever command receipts, and cumulative proof digests.
2. **Reclaim unreachable cold objects in bounded pages:**
   - Call `reconcile_cold_reclamation` to finish any deletion page already pinned at the current head.
   - Call `advance_cold_reclamation` to explicitly select and publish the next bounded deletion page.
   - Failed deletes never advance or fabricate a receipt; reopen resumes deterministically from the pinned head.

## 7. Composable observability (`telic-observability-otel`)

`telic-observability-otel` provides a caller-composed `tracing` + OpenTelemetry Rust / OTLP layer carrying bounded semantic identities (`run_id`, `plan_id`, `scope_id`, `intent_id`) without installing a global subscriber or affecting execution semantics. Telemetry export failures never alter a Run outcome or block a Store CAS.

## 8. Migration runbooks and verification before upgrades

Every one-time storage or control-plane cut is registered in [`docs/migrations/README.md`](migrations/README.md). Each executable runbook distinguishes source implementation from operator execution and specifies owner, scope, preflight checks, stop conditions, rollback, verification, and a non-secret execution record.

Before promoting a new source checkout in a local staging environment:

```sh
# 1. Verify documentation & version-domain source closure
python3 scripts/validate_docs.py
uv run --project sdk/python --frozen python scripts/version_domains.py verify-source-closure

# 2. Verify Z3 inductive safety laws & negative calibration
python3 scripts/verify-formal.py

# 3. Run the routed test harness or full verification suite
./scripts/verify.sh
```

## Where to read next

- Look up failure codes and recovery steps in [Troubleshooting and diagnostics](troubleshooting.md).
- Inspect exact guarantees and limits of every adapter in [Official plugins](plugins.md).
- Review exact-reject version rules in [Version contracts and compatibility](version-contracts.md).
