# Scope Culmination, Bounded Convergence, and `telic.manifest/1`

**Status:** implemented (kernel semantics in `telic-core`, declarative manifest compiler in `telic-manifest`, and standard packages in `packages/`).

Telic elevates verified goal attainment into a first-class kernel law without
putting agent loops, model prompts, or domain-specific verifiers inside the
trusted semantic core.

## Scope Culmination

In `telic.ir/1`, `Operation::Scope` accepts two optional declarative clauses:

```text
Operation::Scope {
  body: Region,
  convergence: Option<ConvergenceSpec>,   // { max_attempts: 1..=32, context_bind }
  criterion: Option<ScopeCriterion>,      // { definition, independent_binding }
  bind: Option<String>,
}
```

When `criterion` is present, the scope is **criterion-guarded**
(`requires_witness == true`):

1. **Deferred mutation gating.** Any mutating `on_scope_commit` effect proposed
   inside `Scope.body` remains in `Admitted`/`Prepared` while the scope is
   `Open`. No nested child scope inside a criterion-guarded scope may bypass
   this gate with an earlier `on_scope_commit` mutation (`seal_plan` rejects
   it statically).
2. **Pure criterion evaluation.** Before `CommitScope`, the runtime evaluates
   `criterion.definition` against the scope's candidate result. Static sealing
   (`seal_plan`) guarantees `criterion.definition` and everything it transitively
   invokes contains no `Mutating` effect, no `Wait`, and no nested `criterion`
   scope.
3. **Closed verdict contract.** The criterion returns a canonical
   `CriterionVerdict` (`telic.criterion-verdict/1`, capped at 128 KiB):
   - `Satisfied { evidence }` — permits culmination.
   - `Violated { fingerprint: { law, checkpoint, code }, counterexample, diagnostics? }` — blocks commit and feeds structured counterexample evidence to the next attempt.
   - `Inconclusive { code, reason }` — blocks commit without fabricating satisfaction.
4. **Self-proving `CulminationWitness`.** Committing a criterion-guarded scope
   requires an admitted `CulminationWitness` Artifact
   (`telic.culmination-witness/1`) whose `verdict_value` is SHA-256 bound to the
   verdict Artifact, whose `verdict_value` is `Satisfied`, and whose
   `(run_id, plan_id, scope_id, scope_attempt)` tuple matches the target Scope.
5. **Independent binding (`independent_binding: true`).** When enabled, static
   sealing rejects shared operations between `Scope.body` and
   `Scope.criterion`, and runtime witness admission requires the resolved
   `provider_id` and `implementation_id` sets of `body` and `criterion` to be
   strictly disjoint. A generator cannot grade its own work.

## Bounded Convergence

When `convergence` is set alongside `criterion`:

- `max_attempts` is statically bounded to `1..=32` (`MAX_SCOPE_ATTEMPTS`).
  Declaring `convergence` without `criterion` is rejected at seal time.
- Each attempt derives a distinct structural identity via
  `plan_scope_id_for_attempt(run_id, plan_id, invocation_id, definition_id, region_path, attempt)`.
- **Monotonic progression.** Attempt `k > 1` may open only after attempt `k - 1`
  has transitioned to `ClosedAborted`.
- **Zero-obligation abort.** Aborting an attempt terminalizes every pre-release
  effect in that attempt to `CancelledBeforeRelease` (`WorldOutcome::NotApplied`)
  and creates zero `Obligation` records.
- **Structured feedback.** When `context_bind` is configured, each subsequent
  attempt receives `{ attempt, max_attempts, prior_verdicts }` as an immutable
  `telic.convergence-context/1` binding so the body can repair against exact
  counterexamples.
- **Typed non-convergence.** Exhausting `max_attempts` without a `Satisfied`
  witness fails the Run with `RunFailureClass::CulminationUnconverged` rather
  than releasing unverified mutations.

## Universal Declarative Manifest (`telic.manifest/1`) and `telic apply`

To make authoring and deploying verified flows uniform across languages and
teams, `crates/telic-manifest` and [`schemas/manifest.schema.json`](../schemas/manifest.schema.json)
define a single four-section YAML/JSON manifest contract (`telic.manifest/1`,
headed by `manifest_version` and `name`):

1. **`imports`** — Ordinary package imports referencing reusable definitions,
   contracts, and criteria using SemVer selectors (`@1`, `@1.0`, or `@1.0.0`,
   resolved against `telic.package/1` declarations such as `telic/oracle@1.0.0`
   and `telic/coding-agent@1.0.0`). Protocol domains themselves remain integer
   generations (`telic.manifest/1`, `telic.ir/1`, `telic.plugin/1`).
2. **`flow`** — Declarative entry definition, local `components` and `effects`
   contracts (input/output JSON Schemas, `output_artifact_kind`, and
   `EffectProfile` safety attributes), local `definitions` using `call`,
   `invoke`, `wait`, `effect`, and `scope` (including `convergence` and either
   named or inline `criterion` lifted deterministically to
   `<scope_site_id>.criterion`), and optional `metadata`.
3. **`bindings`** — Concrete `providers` realization mappings kept strictly
   outside canonical Plan identity, including independent bindings for body vs.
   criterion providers. Each provider may bind either an in-process reference
   `builtin` (`oracle`, `coding_agent`, `self_hosting`, `state_machine`) or an
   external OS subprocess (`command`, `cwd`, `env`, `timeout_ms`) speaking
   canonical `telic.plugin/1` over stdin/stdout (for example via
   `telic plugin-serve <oracle|worktree-agent>`).
4. **`policy`** — Execution mode (`embedded` or `durable`), optional `store`
   (`memory` or `sqlite:<path>`), deterministic Oracle parameters
   (`oracle_driver`, `seed`, `cases`, `max_steps`), required state coverage
   (`min_reach`), and pre-run `calibration_mutants`.

`telic apply` compiles the manifest through the trusted Rust compiler into a
frozen `telic.ir/1` `SealedPlan`, verifies provider bindings (including
`independent_binding` disjointness), and executes or submits the Run through
the standard Engine boundary.

Before executing the Run, `telic apply` enforces the pre-run calibration mutant
gate whenever `policy.calibration_mutants` is non-empty. When `oracle.calibrate`
resolves to an external subprocess provider (`command`), the runner invokes
`telic.plugin/1` `Describe` first—strictly verifying `plugin_version`,
`implementation_id`, and `oracle.calibrate`'s `implementation_revision`—before
calling `oracle.calibrate` with `{ seed, cases, max_steps, calibration_mutants }`
(plus `driver` when `policy.oracle_driver` is configured). The returned
`{ killed, survived }` report is strictly decoded (`deny_unknown_fields`) and
checked for exact mutant accounting: no duplicates in
`policy.calibration_mutants`, `killed`, or `survived`; `killed` and `survived`
strictly disjoint; and `killed ∪ survived == policy.calibration_mutants`. Any
manifest or accounting mismatch fails closed with a validation error, and any
surviving mutant exits with `calibration_failed` (`attempts: 0`) before
`Scope.body` runs. When `oracle.calibrate` is not bound to a subprocess
provider, calibration continues using the built-in `telic-oracle` driver.

## Standard Packages & Reference Examples

Standard packages are ordinary reusable manifests with no special kernel hooks:

- **Oracle package** (`packages/oracle/package.telic.yaml`, `telic/oracle@1.0.0`) —
  Reusable pure criterion definitions (`oracle.verify`, `oracle.verify_patch`,
  `oracle.verify_kernel`, `oracle.verify_command`, `oracle.calibrate`) backed by
  [`plugins/oracle-runner`](../plugins/oracle-runner/Cargo.toml).
- **Coding Agent package** (`packages/coding-agent/package.telic.yaml`,
  `telic/coding-agent@1.0.0`) — Bounded propose-and-verify coding scope
  separating patch generation from independent oracle grading.
- **Examples:**
  - `examples/oracle-verification/telic.yaml` — Minimal oracle-gated scope.
  - `examples/verifiable-coding-agent/telic.yaml` (and its adversarial review in
    `examples/verifiable-coding-agent/ADVERSARIAL_REVIEW.md`) — Multi-attempt
    verifiable coding agent with independent bindings.
  - `examples/self-hosting-telic/telic.yaml` — Telic verifying patches to its
    own kernel; see [Self-Hosting Telic](self-hosting.md).
  - `examples/live-worktree-self-hosting/telic.yaml` — Real external subprocess
    plugins (`telic plugin-serve worktree-agent` + `telic plugin-serve oracle`),
    detached Git worktree staging, and deterministic `./verify.sh` command-gate
    verification.

## Related Documents

- [Oracle verification and calibration](oracle-and-calibration.md) — `telic-oracle` laws, delta shrinking, `min_reach`, and built-in/external `calibration_mutants` gates.
- [Building and binding plugins](building-plugins.md) — Implementing and binding external `telic.plugin/1` subprocess providers.
- [CLI and manifest reference](cli-and-manifest-reference.md) — Exact `telic apply` flags, `telic.manifest/1` schema fields, and `telic.apply-report/1` outcomes.
- [Semantic specification](specification.md) — Normative IR, command, and event rules.
- [Formal verification](formal-verification.md) — Machine-checked Z3 proofs and bisimulation refinement.
- [Self-hosting Telic](self-hosting.md) — Applying culmination and formal gates to Telic itself.
