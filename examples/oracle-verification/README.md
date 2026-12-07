# Oracle Verification

**Status:** `implemented` (executable `telic.manifest/1` example backed by `telic/oracle@1.0.0`, `telic-oracle`, and `telic-manifest`).

This example demonstrates a minimal **criterion-guarded, converging Scope** declared in [`telic.yaml`](telic.yaml). It proves four properties in one run:

1. **Pre-run calibration mutant gate:** all three declared `policy.calibration_mutants` (`mutant.skip_underflow_guard`, `mutant.stale_commit_seq`, `mutant.leak_pending_on_reset`) must be killed by `oracle.state_machine` before `Scope.body` runs.
2. **Independent verification (`independent_binding: true`):** the state-machine proposer (`state-machine-proposer`) and the verifier (`oracle-runner`) are bound to strictly disjoint providers and implementations.
3. **Zero-write rejection on Attempt 1:** Attempt 1 proposes a defective ledger candidate and stages `state_machine.publish` (`on_scope_commit`). The Oracle returns `Violated` with a shrunk counterexample, aborting Attempt 1 with zero released obligations.
4. **Verified convergence and coverage (`min_reach`) on Attempt 2:** Attempt 2 repairs using `attempt_ctx.prior_verdicts`, satisfies all laws and all five `min_reach` state tags, admits a `CulminationWitness`, and dispatches `state_machine.publish` exactly once.

## Run it with `telic apply`

From the repository root:

```sh
cargo build -p telic-cli
./target/debug/telic apply examples/oracle-verification/telic.yaml
```

You can also inspect the compiled `SealedPlan` and resolved package imports without executing:

```sh
./target/debug/telic manifest compile examples/oracle-verification/telic.yaml
```

Or run the bundled Rust binary and automated test directly:

```sh
cargo run -p telic-example-oracle-verification
cargo test -p telic-example-oracle-verification
```

## What to inspect in the output

`telic apply` prints a canonical `telic.apply-report/1` JSON document showing:

- `"outcome": "completed"`
- `"attempts": 2`
- `"calibration_mutants_killed"` containing all three mutants and `"calibration_mutants_survived": []`
- `"reached_states"` covering all five `policy.min_reach` tags (`state.init`, `state.pending_positive`, `state.withdraw_rejected`, `state.committed`, `state.reset`)
- `"witness"` carrying the `Satisfied` `CulminationWitness` with disjoint `body_providers` and `criterion_providers`.

## What to read next

- Read [`telic.yaml`](telic.yaml) and [`src/main.rs`](src/main.rs) side by side.
- Learn how `SplitMix64`, delta shrinking, `min_reach`, and external `oracle.calibrate` work in [Oracle verification and calibration](../../docs/oracle-and-calibration.md).
- Step up to a multi-package coding workflow in [Verifiable coding agent](../verifiable-coding-agent/README.md).
