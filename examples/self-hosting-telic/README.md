# Self-Hosting Telic

**Status:** `implemented` (declarative `telic.manifest/1` example demonstrating `oracle.verify_kernel`, calibration mutants, and independent-binding culmination).

This example packages Telic's self-modification loop into [`telic.yaml`](telic.yaml) using ordinary `telic.manifest/1` contracts and `telic/oracle@1`:

- `Scope.body` (`telic-maintainer`) proposes a candidate kernel change and stages `repo.publish_candidate` (`on_scope_commit`).
- `Scope.criterion` (`oracle-runner`, `independent_binding: true`) runs `oracle.verify_kernel` (`oracle.kernel_refinement`), enforcing SMT witness soundness, frozen version-domain integrity, and deterministic replay checks.
- Pre-run calibration kills `mutant.drop_witness_check`, `mutant.mutate_frozen_domain`, and `mutant.non_deterministic_order`, and `policy.min_reach` requires `kernel.candidate_loaded`, `kernel.smt_checked`, `kernel.version_domain_checked`, and `kernel.replay_checked`.

## Run it

From the repository root:

```sh
cargo build -p telic-cli
./target/debug/telic apply examples/self-hosting-telic/telic.yaml
```

Or run the Rust crate and test directly:

```sh
cargo run -p telic-example-self-hosting-telic
cargo test -p telic-example-self-hosting-telic
```

For the full architectural walkthrough, see [Self-hosting Telic](../../docs/self-hosting.md) and [Live worktree self-hosting](../live-worktree-self-hosting/README.md).
