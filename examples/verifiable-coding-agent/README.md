# Verifiable Coding Agent

**Status:** `implemented` (executable `telic.manifest/1` workflow importing `telic/oracle@1.0.0` and `telic/coding-agent@1.0.0`, including durable SQLite crash/reopen verification).

This example shows how to structure a **bounded propose-and-verify coding loop** without putting an Agent Loop inside the Telic kernel:

```mermaid
flowchart TB
    cal["Calibration Gate<br/>kill 3 patch-safety mutants before Attempt 1"]
    a1["Attempt 1 (coding-agent)<br/>proposes buggy patch + stages workspace.apply_patch"]
    o1["Independent Oracle (oracle.verify_patch)<br/>Violated + shrunk counterexample"]
    abort["AbortScope<br/>0 obligations · 0 workspace writes"]
    a2["Attempt 2 (coding-agent)<br/>reads attempt_ctx.prior_verdicts -> repairs patch"]
    o2["Independent Oracle (oracle.verify_patch)<br/>Satisfied + all 5 min_reach tags"]
    commit["CommitScope + CulminationWitness<br/>workspace.apply_patch dispatches once"]

    cal --> a1 --> o1 --> abort --> a2 --> o2 --> commit
```

## Key guarantees demonstrated

- **Package composition via SemVer selectors:** [`telic.yaml`](telic.yaml) imports both `telic/oracle@1` and `telic/coding-agent@1` with zero local contract duplication.
- **Disjoint generator and grader:** `independent_binding: true` ensures `coding-agent` (`Scope.body`) and `oracle-runner` (`Scope.criterion`) share neither operations nor providers/implementations.
- **Pre-run calibration and coverage:** `oracle.patch_safety` kills `mutant.bypass_bounds_check`, `mutant.nondeterministic_tiebreak`, and `mutant.allow_path_escape`, and requires all five `min_reach` tags (`patch.loaded`, `patch.path_checked`, `patch.oob_probed`, `patch.in_bounds_probed`, `patch.sort_probed`).
- **Durable SQLite replay:** the test suite executes the same manifest against a real `SQLite` store, closes and reopens the database, and verifies `CulminationWitness` persistence and `Machine::verify_replay()`.

## Run it

From the repository root:

```sh
cargo build -p telic-cli
./target/debug/telic apply examples/verifiable-coding-agent/telic.yaml
```

Run in durable SQLite mode directly from the CLI:

```sh
./target/debug/telic apply examples/verifiable-coding-agent/telic.yaml \
  --store sqlite:/tmp/telic-coding-agent.sqlite \
  --run-id run:coding-agent-demo
```

Run the bundled binary and unit/durable crash-reopen tests:

```sh
cargo run -p telic-example-verifiable-coding-agent
cargo test -p telic-example-verifiable-coding-agent
```

## What to read next

- Inspect [`telic.yaml`](telic.yaml), [`src/main.rs`](src/main.rs), and the security/failure review in [`ADVERSARIAL_REVIEW.md`](ADVERSARIAL_REVIEW.md).
- Upgrade from built-in providers to real external OS subprocesses and Git worktrees in [Live worktree self-hosting](../live-worktree-self-hosting/README.md).
- Read [Culmination and `telic.yaml`](../../docs/culmination-and-manifest.md) for the full kernel and manifest semantics.
