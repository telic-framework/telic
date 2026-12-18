# Changelog

All notable changes to Telic are documented in this file.

## [Unreleased]

- Add workspace auto-discovery (`telic.workspace.{yaml,yml,json}` and `telic/workspace.{yaml,json}`) with `.git` boundary stops, local `.telic/config.local.*` overrides, strict `CLI > TELIC_* env > local > repo` precedence, and `Scope.criterion` `scope_envelope: $input` ergonomics plus compile-time double-`candidate` lint warnings.
- Upgrade `telic plugin-serve` with vendor-neutral `cli-agent` (direct-argv isolated detached git-worktree execution with `stdin`/`file`/`arg` prompt delivery, non-ignored new-file diff capture, atomic receipts, and truthful reconciliation) and `command-oracle` (baseline dry-run + 4-state `killed`/`survived`/`timed_out`/`unviable` command mutation calibration).
- Add single-run durable recovery (`telic resume` with co-located `SqliteClock`, explicit expiry-proven `--takeover`, and `--reconcile` for `Unknown` effects) and durable SQLite multi-task DAG convergence (`telic backlog run|resume|status` and `telic apply --backlog`).
- Add first-class `telic evolve` CLI wrapping live evolution (`publish`, `register`, `relink`, `rollout`, `observe`, `gate`, `pin`, `restart`) plus porcelain commands (`plan`/`diff` read-only dry-run with CI exit codes `0`/`1`/`2`, `status` with Rainbow Deployment run counts, `promote`, and `rollback`).

## [0.1.0] - 2026-12-05

- Establish the Telic (`telic-framework/telic`) Genesis semantic execution fabric
  with frozen IR, authenticated durable single-domain storage, bounded virtual
  work, live evolution, cross-Run Resources, optional Agent interaction plugin,
  and four-language SDKs.
- Surface decoded terminal failure and verdict payloads in `telic.apply-report/1`
  and `telic inspect`, prune unreferenced `telic.package/1` exports during
  manifest compilation while rejecting unknown provider bindings, and support
  multi-driver `calibration_suites` plus `${MANIFEST_DIR}` subprocess provider
  path interpolation.
