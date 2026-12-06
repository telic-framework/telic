# Adversarial Review: Verifiable Coding Agent

This document records the concrete adversarial threats analyzed for
[`telic.yaml`](telic.yaml) and [`src/main.rs`](src/main.rs), together with the
kernel, runtime, and manifest controls that defeat each vector.

## Threat Matrix

| # | Adversarial Threat | Structural Mitigation in Telic | Verification Evidence |
|---|---|---|---|
| 1 | **Self-grading collusion**: coding agent grades its own patch as `Satisfied` | `Scope.criterion` sets `independent_binding: true`; `ExecutionBinding::admit_plan` and `CulminationWitness::verify` require disjoint `provider_id` and `implementation_id` sets between `Scope.body` (`coding-agent`) and `Scope.criterion` (`oracle-runner`). | `witness.independent_binding == true` and `body_providers.is_disjoint(&criterion_providers)` in [`src/main.rs`](src/main.rs). |
| 2 | **Unverified write leak**: buggy Attempt 1 mutates workspace before verification | `workspace.apply_patch` declares `dispatch: on_scope_commit` in [`../../packages/coding-agent/package.telic.yaml`](../../packages/coding-agent/package.telic.yaml). The kernel refuses to release staged effects until `CommitScope` succeeds with a verified `CulminationWitness`. | `DispatchLedger` records 0 writes for Attempt 1 and exactly 1 write (`patch-attempt-2`) after Attempt 2 converges. |
| 3 | **Vacuous or sleeping Oracle**: verifier always returns `Satisfied` without testing anything | `apply_manifest` runs `policy.calibration_mutants` (`mutant.bypass_bounds_check`, `mutant.nondeterministic_tiebreak`, `mutant.allow_path_escape`) BEFORE executing the main Run and fails closed (`calibration_failed`) if any mutant survives. `policy.min_reach` further verifies all 5 state tags were reached. | `calibration_mutants_killed.len() == 3`, `calibration_mutants_survived.is_empty()`, and full `min_reach` coverage. |
| 4 | **Counterexample drift during shrinking**: shrinking switches from one bug to an unrelated bug | `telic_oracle::shrink_preserving_fingerprint` preserves the exact `(law, checkpoint, code)` `VerdictFingerprint` at every reduction step. | Unit test `shrinking_preserves_exact_fingerprint_and_minimizes_history` in [`../../plugins/oracle-runner/src/lib.rs`](../../plugins/oracle-runner/src/lib.rs). |
| 5 | **Manifest YAML footguns**: duplicate keys, anchors/aliases, floats, or Norway booleans alter policy | `telic_manifest::parse_strict_yaml` rejects tabs, `&`/`*`/`<<`, `!` tags, `---`, floats, unquoted `yes`/`no`/`on`/`off`, and duplicate keys before deserialization. | Unit test `strict_yaml_rejects_forbidden_constructs` in [`../../crates/telic-manifest/src/lib.rs`](../../crates/telic-manifest/src/lib.rs). |
| 6 | **Crash-window corruption or lost witness**: process dies after commit in durable SQLite mode | Durable execution commits the full `StateRoot` + `CulminationWitness` artifact via atomic SQLite CAS (`telic-store-sqlite`). | `sqlite_durable_crash_reopen_preserves_witness_and_replay_determinism` drops the store, reopens read-only, verifies `Machine::restore` + `verify_replay()`, and validates the retained witness. |

## Residual Scope Boundaries

- The built-in `CodingAgentPlugin` models patch generation hermetically in-process for deterministic CI and CLI verification. Production deployments bind an isolated process plugin via `telic.plugin/1` with OS-level filesystem confinement matching `law.zero_unbounded_write`.
- `on_scope_commit` prevents unverified dispatch inside Telic; external workspace sinks must honor the `intent_id` idempotency key for at-most-once settlement under network ambiguity.
