# Oracle Verification and Calibration

**Status:** `implemented` (`plugins/oracle-runner` crate `telic-oracle`, standard package `packages/oracle/package.telic.yaml`, manifest runner in `crates/telic-manifest/src/runner.rs`, and focused suites `rust-oracle-plugin` + `rust-manifest`).

A scope criterion is only as trustworthy as the verifier behind it. A trivial verifier that always returns `Satisfied` — or never reaches the interesting states of the system under test — can pass a broken candidate with a valid-looking witness.

Telic's reference Oracle runner (`telic-oracle`) closes that gap with five interlocking mechanisms:

1. **Formal `OracleLaw` declarations** tied to an independent reference model.
2. **Deterministic seeded history generation** (`SplitMix64`) for reproducible failure traces.
3. **Fingerprint-preserving delta shrinking** that minimizes counterexamples without drifting onto an unrelated error.
4. **`min_reach` state-coverage enforcement** that turns vacuous passes into `Inconclusive`.
5. **Pre-run `calibration_mutants` survival gates** (both built-in and external subprocess `oracle.calibrate`) that prove the Oracle actually kills known bugs **before** `Scope.body` ever runs.

## 1. The `telic apply` verification pipeline

```mermaid
flowchart TB
    compile["1. Compile telic.yaml<br/>resolve SemVer imports, lift inline criteria, seal telic.ir/1 Plan"]
    cal{"2. Calibration Gate<br/>policy.calibration_mutants non-empty?"}
    cal_fail["calibration_failed<br/>attempts = 0 (Scope.body never runs)"]
    exec["3. Execute SealedPlan<br/>Scope.body -> Scope.criterion -> CulminationWitness<br/>up to max_attempts (1..=32)"]
    reach{"4. Coverage Gate<br/>all policy.min_reach tags observed?"}
    reach_fail["min_reach_failed"]
    ok["completed<br/>emit telic.apply-report/1 with witness & reached_states"]

    compile --> cal
    cal -->|"any mutant survives"| cal_fail
    cal -->|"0 survived (or none declared)"| exec
    exec -->|"converged"| reach
    reach -->|"missing tag"| reach_fail
    reach -->|"all reached"| ok
```

## 2. Standard package `telic/oracle@1.0.0`

Importing `telic/oracle@1` (or `@1.0` / `@1.0.0`) from `packages/oracle/package.telic.yaml` exports five pure, observational-only components backed by `OraclePlugin` (`implementation_id: "telic.plugin.oracle-runner"`, `revision: "oracle-runner-v1"`):

| Component | Default driver / behavior | Use it for |
| --- | --- | --- |
| `oracle.verify` | `oracle.state_machine` (`telic.oracle.state-machine/1`) | General state-machine & invariant verification against a reference model |
| `oracle.verify_patch` | `oracle.patch_safety` (`telic.oracle.patch-safety/1`) | Bounds checking, deterministic tie-breaking, and path-escape checks on candidate patches |
| `oracle.verify_kernel` | `oracle.kernel_refinement` (`telic.kernel.refinement/1`) | Kernel witness, version-domain, and deterministic replay checks |
| `oracle.verify_command` | `run_command_gate` | Executing an explicit argv check (such as `["sh", "./verify.sh"]`) in an isolated working directory |
| `oracle.calibrate` | `check_calibration_mutants` | Running declared `calibration_mutants` against the driver's reference candidate |

`OraclePlugin` rejects any `PrepareEffect`, `DispatchEffect`, or `ReconcileEffect` request as a plugin defect — an Oracle can never perform mutating effects.

## 3. Laws, seeded histories, and fingerprint-preserving shrinking

An `OracleDriver` pairs a concrete system under test with an independent reference model:

- **`OracleLaw`**: declares `{ id, statement, authority, limits }`. When a law fails, `OracleLaw.id` becomes `VerdictFingerprint.law`.
- **`SplitMix64`**: generates `cases` independent operation histories (default `24`), each up to `max_steps` operations (default `12`), from a 64-bit `seed` (default `0x5445_4c49_4301`).
- **Fingerprint-preserving shrinking (`shrink_preserving_fingerprint`)**: when a history violates a law with `VerdictFingerprint { law, checkpoint, code }`, the engine reduces the history by removing steps while requiring the **exact same `VerdictFingerprint`** to reproduce. The minimized counterexample is returned inside `CriterionVerdict::Violated { fingerprint, counterexample, diagnostics }` and passed into the next convergence attempt via `convergence.context_bind` (`prior_verdicts`).

## 4. State coverage (`policy.min_reach`)

Passing all generated cases is not sufficient if the test generator never exercised critical states. Declaring `policy.min_reach` lists state tags (for example `state.init`, `state.withdraw_rejected`, `state.committed`, `state.reset`) that must be recorded at least once across the run:

- Inside `run_oracle_verification`, if all laws pass but any `min_reach` tag was never observed, the Oracle returns `CriterionVerdict::Inconclusive { code: "min_reach_not_satisfied", reason: ... }` instead of fabricating `Satisfied`.
- At the end of `telic apply`, the manifest runner also checks observed state tags (including `witness.verdict_value.evidence.reached_states`) against `policy.min_reach`, returning `ApplyReport.outcome = "min_reach_failed"` if any required tag is absent.

## 5. Pre-run calibration mutant gate (`policy.calibration_mutants`)

Before executing `Scope.body`, `telic apply` checks every mutant declared in `policy.calibration_mutants` against a known-good reference candidate:

```yaml
policy:
  mode: embedded
  oracle_driver: oracle.state_machine
  seed: 42
  cases: 32
  max_steps: 10
  min_reach:
    - state.init
    - state.pending_positive
    - state.withdraw_rejected
    - state.committed
    - state.reset
  calibration_mutants:
    - mutant.skip_underflow_guard
    - mutant.stale_commit_seq
    - mutant.leak_pending_on_reset
```

Every mutant must be **killed** (trigger a law violation) under the configured `seed`, `cases`, and `max_steps`. If even one mutant survives:

- `telic apply` exits non-zero with `ApplyReport.outcome = "calibration_failed"`, `attempts = 0`, and lists both `calibration_mutants_killed` and `calibration_mutants_survived`.
- `Scope.body` never executes and zero effects are staged or dispatched.

### Built-in vs. external subprocess `oracle.calibrate`

`telic apply` supports two calibration execution paths:

1. **External subprocess provider (`command` binding for `oracle.calibrate`):**
   - Invokes `telic.plugin/1` `Describe` first and strictly verifies `plugin_version == "telic.plugin/1"`, exact `implementation_id`, and exact `implementation_revision` for `"oracle.calibrate"`.
   - Rejects duplicate mutant IDs in `policy.calibration_mutants` before invoking the provider.
   - Calls `oracle.calibrate` with `{ seed, cases, max_steps, calibration_mutants }` (plus `driver` when `policy.oracle_driver` is configured).
   - Strictly decodes (`deny_unknown_fields`) `{ killed, survived }` and proves exact mutant accounting:
     - no duplicates in `killed` or `survived`;
     - `killed` and `survived` are strictly disjoint;
     - `killed ∪ survived == policy.calibration_mutants`.
   - Any protocol, manifest, or accounting mismatch fails closed with a validation error; any surviving mutant fails closed with `calibration_failed`.
2. **Built-in driver fallback:** When `oracle.calibrate` is not bound to a subprocess provider, `telic apply` runs `check_calibration_mutants` directly against the built-in `telic-oracle` driver selected by `policy.oracle_driver` (defaulting to `oracle.state_machine`).

## 6. Deterministic command gate (`oracle.verify_command`)

For real repository or build checks (such as running `sh ./verify.sh` or `cargo test` inside a staged Git worktree), `oracle.verify_command` wraps a bounded subprocess execution into a `CriterionVerdict`:

- **Input fields:**
  - `command`: required non-empty `string[]` argv (never passed through an implicit shell unless you explicitly invoke `["sh", ...]`).
  - `cwd`: optional working directory; if omitted, falls back to `candidate.worktree_path` or `candidate.cwd`.
  - `env`: optional map of extra string environment variables.
  - `timeout_ms`: optional positive wall-clock timeout in milliseconds (default `30_000`).
  - `check_id`: optional law identifier (default `"oracle.command_gate"`).
- **Evidence bounds:** captures at most **64 KiB** (`MAX_COMMAND_OUTPUT_BYTES`) per stream (`stdout` and `stderr`).
- **Closed verdict mapping:**
  - Exit status `0` -> `Satisfied { evidence: { check_id, command, cwd, exit_code: 0, stdout, stderr, reached_states: ["state.command_gate_passed"] } }`.
  - Non-zero exit status -> `Violated { fingerprint: { law: check_id, checkpoint: "command_exit", code: "nonzero_exit" }, counterexample, diagnostics }`.
  - Timeout, missing executable, or malformed input -> `Inconclusive { code, reason }` (never silently treated as `Satisfied`).

See [Live worktree self-hosting](../examples/live-worktree-self-hosting/README.md) for a complete runnable example pairing `telic plugin-serve oracle` (`oracle.verify_command`) with `telic plugin-serve worktree-agent`.

## 7. Writing a custom `OracleDriver`

To verify your own domain in Rust, implement `telic_oracle::OracleDriver` (`driver_id`, `laws`, `generate_step`, `run_history`, `reference_candidate`), register it on `OraclePlugin::register_driver(...)`, and expose it either in-process or as a standalone subprocess binary using `telic_oracle::serve_plugin_host_stdio(&mut plugin)`.

## Where to read next

- Run the end-to-end [Oracle verification example](../examples/oracle-verification/README.md).
- Build external `telic.plugin/1` verifiers in [Building and binding plugins](building-plugins.md).
- Pair runtime Oracle checks with machine-checked Z3 proofs in [Formal verification](formal-verification.md).
