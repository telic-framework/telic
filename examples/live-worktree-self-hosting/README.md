# Live Worktree Self-Hosting

**Status:** `implemented` (real external OS subprocess plugins via `telic plugin-serve`, detached Git worktree staging, `oracle.verify_command`, and `independent_binding: true`).

Unlike the in-process examples, this workflow spawns **two separate external OS subprocesses** speaking canonical `telic.plugin/1` over stdin/stdout and verifies edits against a real Git repository and shell gate (`sh ./verify.sh`):

1. **`worktree-agent`** (`telic plugin-serve worktree-agent`) — implements `coding_agent.propose_patch` (staging candidate file edits inside an isolated detached `git worktree`) and `workspace.apply_patch` (`on_scope_commit`, applying the verified patch once with `git apply --index`, recording `.git/telic-applied/<hash>.json`, and pruning worktrees).
2. **`oracle-runner`** (`telic plugin-serve oracle`) — implements `oracle.verify_command`, executing `["sh", "./verify.sh"]` inside the staged worktree with bounded 64 KiB stdout/stderr capture and a hard timeout.

## How the two attempts unfold

- **Attempt 1:** `worktree-agent` stages `lib.txt = "value=13\n"` in a detached worktree and proposes `workspace.apply_patch`. `oracle-runner` runs `sh ./verify.sh` (`grep -q '^value=42$' lib.txt`), which exits non-zero. The Oracle emits `Violated`, the scope aborts with **zero writes** to the main repository, and the counterexample flows into Attempt 2.
- **Attempt 2:** `worktree-agent` stages `lib.txt = "value=42\n"` in a fresh detached worktree. `sh ./verify.sh` exits `0`, `oracle-runner` emits `Satisfied` with `reached_states: ["state.command_gate_passed"]`, the kernel admits a `CulminationWitness` with disjoint subprocess providers, and `workspace.apply_patch` applies the verified patch once.

## Run it

From the repository root (ensure `telic` is built so `command: ["telic", "plugin-serve", ...]` resolves cleanly):

```sh
cargo build -p telic-cli
cargo run -p telic-example-live-worktree-self-hosting
```

Run the automated end-to-end test suite:

```sh
cargo test -p telic-example-live-worktree-self-hosting
```

You can also compile [`telic.yaml`](telic.yaml) directly with the CLI to inspect its sealed `PlanId`, SemVer imports (`telic/oracle@1.0.0`, `telic/coding-agent@1.0.0`), and binding digest:

```sh
./target/debug/telic manifest compile examples/live-worktree-self-hosting/telic.yaml
```

## What to read next

- Read [`telic.yaml`](telic.yaml) and [`src/main.rs`](src/main.rs) to see how subprocess `command` bindings and `oracle.verify_command` inputs are wired.
- Learn how to build your own external `telic.plugin/1` provider in [Building and binding plugins](../../docs/building-plugins.md).
- Read [Self-hosting Telic](../../docs/self-hosting.md) and [Formal verification](../../docs/formal-verification.md) for the kernel verification loop and Z3 proofs.
