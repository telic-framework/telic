# Documentation Architecture and Contributing

**Status:** `implemented` (authoring policy in [`docs/AGENTS.md`](AGENTS.md), single-source website mapping in [`website/src/lib/docs-map.ts`](../website/src/lib/docs-map.ts), and automated link/table verification in [`scripts/validate_docs.py`](../scripts/validate_docs.py)).

Telic treats documentation as part of the engineering contract, not marketing copy. This guide explains how documentation is organized, where new content belongs, and which gates must pass before a documentation change is accepted.

## 1. Authority precedence

When documentation and implementation ever disagree, resolve conflicts using the hierarchy defined in [`AGENTS.md`](../AGENTS.md):

1. Executable tests, frozen JSON Schemas (`schemas/*.schema.json`), and live code.
2. The nearest `AGENTS.md` in the target directory.
3. [`docs/specification.md`](specification.md) for normative semantics.
4. [`docs/architecture.md`](architecture.md) for realization guidance.
5. Guides, examples, explanations, and research notes.

Never silently invent new semantics in a concept page, guide, or research note. Any new semantic object or transition must map to live code, schema, and a conformance test — or be explicitly marked `proposed`.

## 2. Page types (Diátaxis + Spec/Implementation split)

Telic organizes public documentation using the four [Diátaxis](https://diataxis.fr/) quadrants while keeping normative specification, implementation status, and maintainer runbooks cleanly separated:

| Content type | Sidebar group(s) | Purpose | Authoring rules |
| --- | --- | --- | --- |
| **Tutorial / Entry** | `Start here`, `Examples` | Guided, verifiable hands-on learning from a fresh checkout | Every command and output snippet must be runnable against the current source tree. |
| **Explanation** | `Concepts`, `Decisions & Governance` | Mental models, tradeoffs, architecture rationale, ADRs | Explain *why* and *how pieces relate*; link to `specification.md` instead of copying normative rules. |
| **How-to Guide** | `Guides` | Goal-oriented instructions for real integration tasks (SDKs, manifests, Oracles, plugins, formal verification) | Name user-facing capabilities directly; keep internal profile labels (`M0`–`M6`) out of user guides unless cross-referencing the roadmap. |
| **Reference** | `Reference`, `Concepts -> Glossary` | Dry, exact lookup (Specification, CLI/Manifest Reference, Version Contracts, Conformance, Testing) | Mirror live code and frozen schemas exactly; never hand-edit generated files such as `docs/version-domains.md`. |

## 3. Required status labeling

Every public document must clearly state its status using two complementary vocabularies:

- **Document-level behavior status** (required by [`docs/AGENTS.md`](AGENTS.md)): `implemented`, `partial`, `proposed`, or `historical`.
- **Release & conformance status ladder** (defined in [Conformance and status](conformance.md#status-ladder)): distinguish `source-implemented`, `partial terminal candidate; validation pending`, `released/published`, `operator-migrated`, and `deployed`. Never describe an unreleased source checkout as published, released, or production-deployed.

## 4. Single-source-of-truth website compilation

Except for the two site-specific entry pages (`website/content/docs/index.mdx` and `website/content/docs/quick-start.mdx`), every page on the Telic website is compiled **directly from repository Markdown** via [`website/src/lib/docs-map.ts`](../website/src/lib/docs-map.ts) and [`website/source.config.ts`](../website/source.config.ts):

- Never copy a `docs/*.md` or `examples/*/README.md` file into `website/content/docs/`.
- Use normal relative Markdown links inside `docs/` and `examples/` (for example `[Glossary](glossary.md)`). At build time, `remarkRepositoryDoc` rewrites links targeting published pages into `/docs/<slug>` routes and links targeting repository-only files into GitHub blob URLs.
- Use fenced ` ```mermaid ` blocks for diagrams. Both GitHub and the website (via `remarkMermaid` + ELK layout) render them natively.
- Keep all public documentation and website pages in **English**. Maintainer-only operational material (`docs/releasing.md`, `docs/migrations/`, `docs/profiles/`, generated `docs/version-domains.md`, and internal research records) stays in the repository and is linked where relevant rather than duplicated onto the site.

## 5. Verification checklist before committing

Run these checks whenever you add or edit documentation, examples, or website navigation:

```sh
# 1. Validate all repository-local Markdown links and docs/version-domains.md parity
python3 scripts/validate_docs.py

# 2. Build the website to verify docs-map.ts entries, MDX, Mermaid, and TypeScript types
pnpm --dir website install --frozen-lockfile
pnpm --dir website build
```

When your change also touches runnable example instructions, CLI flags, manifest snippets, or formal verification commands, re-run the affected executable witness:

```sh
# Example suites & CLI manifest checks
cargo test -p telic-example-hello-world \
  -p telic-example-oracle-verification \
  -p telic-example-verifiable-coding-agent \
  -p telic-example-self-hosting-telic \
  -p telic-example-live-worktree-self-hosting

# Inductive Z3 proofs + negative self-calibration check (if formal docs changed)
python3 scripts/verify-formal.py
```

Note on version-domain source closure: when preparing a PR/merge to `main`, remember that `version-domain-source` checks `source_generation.source_snapshot_digest` in `versioning/version-domains.json` over all public-export paths (see [`versioning/README.md`](../versioning/README.md)).

## Related Documents

- [`docs/AGENTS.md`](AGENTS.md) — Normative contributor checklist for documentation changes.
- [`CONTRIBUTING.md`](../CONTRIBUTING.md) — Repository development setup and commit conventions.
- [Testing and verification](testing.md) — Full evidence topology and harness routing rules.
