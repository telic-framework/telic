# Version Contracts and Compatibility

**Status:** `implemented` (single source of truth in [`versioning/version-domains.json`](../versioning/version-domains.json), validated by [`scripts/version_domains.py`](../scripts/version_domains.py), with generated full inventory in [`docs/version-domains.md`](version-domains.md)).

Telic uses an explicit, machine-checked version authority rather than ad-hoc version strings or silent backward-compatibility fallbacks.

## 1. Two distinct versioning layers

Telic intentionally separates **wire/semantic/persistence protocol generations** from **ordinary reusable package versions**:

| Layer | Format | Compatibility policy | Examples |
| --- | --- | --- | --- |
| **Protocol, semantic, persistence, binding, and receipt domains** | `<namespace>/<integer>` (`telic.<domain>/1`) | **`exact-reject`** — an installed binary admits only its exact registered generation and schema digest; predecessor or unknown generations fail closed with zero fallback or shape probing | `telic.ir/1`, `telic.engine/1`, `telic.plugin/1`, `telic.manifest/1`, `telic.resource/1`, `telic.sqlite-store/1`, `telic.directory-store/1`, `telic.criterion-verdict/1`, `telic.culmination-witness/1` |
| **Reusable manifest packages (`telic.package/1`)** | SemVer selectors (`@1`, `@1.0`, `@1.0.0`) | Resolved at manifest compile time against declared `package_id` versions (`<scope>/<name>@<major>.<minor>.<patch>`); sealed Plans pin the exact compiled definitions | `telic/oracle@1.0.0`, `telic/coding-agent@1.0.0` |

## 2. Single source of truth: `versioning/version-domains.json`

Every production identity literal — public wire envelopes, Artifact kinds, Merkle/hash separators, content-ID domains, persistence records, store generations, SDK literals, and release receipts — must be registered in [`versioning/version-domains.json`](../versioning/version-domains.json) (**341 exact-reject domains** in the current source tree).

The validator (`scripts/version_domains.py`) enforces four structural invariants:

1. **No hidden version literals:** Production Rust source scanning (excluding `#[cfg(test)]` modules) verifies that every versioned identity constant and `content_id` separator has one real registered owner.
2. **Exact schema-fragment authentication:** Each domain binds its root or supporting JSON Schema fragment (`(path, fragment)`) and SHA-256 bytes, closing every external `$ref` and Cargo dependency edge.
3. **Conformance linkage:** Every domain names one or more concrete leaf suites in [`tests/harness/suites.toml`](../tests/harness/suites.toml) that prove its contract.
4. **Generated documentation table:** [`docs/version-domains.md`](version-domains.md) is **generated** by `scripts/version_domains.py generate-docs` and verified by `scripts/validate_docs.py` (`check-docs`). Never hand-edit `docs/version-domains.md` or duplicate its table in another document.

## 3. Core public domains at a glance

For the complete 341-domain inventory, inspect the generated table in [`docs/version-domains.md`](version-domains.md) or the canonical registry in [`versioning/version-domains.json`](../versioning/version-domains.json). Key public entry domains include:

| Domain | Kind | Owner | Schema |
| --- | --- | --- | --- |
| `telic.ir/1` | semantic | `telic-core` | [`schemas/plan-candidate.schema.json`](../schemas/plan-candidate.schema.json), [`schemas/sealed-plan.schema.json`](../schemas/sealed-plan.schema.json) |
| `telic.artifact/1` | semantic | `telic-core` | [`schemas/durable-storage.schema.json`](../schemas/durable-storage.schema.json), [`schemas/engine-protocol.schema.json`](../schemas/engine-protocol.schema.json) |
| `telic.engine/1` | wire | `telic-runtime` | [`schemas/engine-protocol.schema.json`](../schemas/engine-protocol.schema.json) |
| `telic.plugin/1` | wire | `telic-runtime` | [`schemas/plugin-protocol.schema.json`](../schemas/plugin-protocol.schema.json) |
| `telic.effect-provider-attempt/1` | receipt | `telic-runtime` | [`schemas/plugin-protocol.schema.json`](../schemas/plugin-protocol.schema.json) |
| `telic.manifest/1` / `telic.package/1` / `telic.apply-report/1` | wire | `telic-manifest` | [`schemas/manifest.schema.json`](../schemas/manifest.schema.json) |
| `telic.criterion-verdict/1` / `telic.culmination-witness/1` | semantic | `telic-core` | [`schemas/engine-protocol.schema.json`](../schemas/engine-protocol.schema.json) |
| `telic.oracle-report/1` | receipt | `telic-oracle` | — (`rust-oracle-plugin`) |
| `telic.resource/1` | semantic | `telic-resource` | [`schemas/resource.schema.json`](../schemas/resource.schema.json) |
| `telic.wait-activation/1` | wire | `telic-durable-protocol` | [`schemas/wait-activation.schema.json`](../schemas/wait-activation.schema.json) |
| `telic.durable-control/1` | wire | `telic-durable` | [`schemas/durable-control.schema.json`](../schemas/durable-control.schema.json) |
| `telic.live-evolution-control/1` | wire | `telic-profile-protocol` | [`schemas/live-evolution-control.schema.json`](../schemas/live-evolution-control.schema.json) |
| `telic.sqlite-store/1` / `telic.directory-store/1` | binding | `telic-store-sqlite` / `telic-directory-store` | — (`protocol`, store suites) |
| `telic.activation-http-spool/1` / `telic.activation-timer-store/1` | persistence | `telic-activation-http` / `telic-activation-timer` | — (`rust-activation-http` / `rust-activation-timer`) |
| `telic.release-bom/1` | receipt | `release-governance` | [`schemas/release-bom.schema.json`](../schemas/release-bom.schema.json) |

## 4. Compatibility rules and physical storage generations

- **Fail-closed persistence generations:** Official store and activation adapters (`telic.sqlite-store/1`, `telic.directory-store/1`, `telic.activation-http-spool/1`, `telic.activation-timer-store/1`) reject predecessor physical generations with `unsupported_store_generation`. There is no silent legacy reader, alias, or in-place repair path.
- **No cross-generation SDK mixing:** Always build `telic-cli` and consume the Rust, TypeScript, Python, or Go SDK from the same reviewed checkout. Previously published `0.2.0` packages predate the terminal `/1` contract and are incompatible.
- **Source-snapshot provenance:** `versioning/version-domains.json` binds `source_generation.source_snapshot_digest` over all public-export Git paths (modes, types, and exact blob bytes, excluding the registry itself). Combined with `telic.release-bom/1` (`schemas/release-bom.schema.json`), this ties a future release's package bytes, schema digests, and registry digest to one immutable source snapshot.

## 5. Operator migrations and verification commands

Every one-time store, data, or external control-plane transition is registered in [`docs/migrations/README.md`](migrations/README.md), distinguishing source implementation from operator execution with preflight, stop conditions, rollback, verification, and non-secret execution records.

Verify version-domain documentation and source closure locally:

```sh
# Check local Markdown links and generated docs/version-domains.md parity
python3 scripts/validate_docs.py

# Verify complete registry closure against the workspace source snapshot
uv run --project sdk/python --frozen python scripts/version_domains.py verify-source-closure
```

## Related Documents

- [`versioning/README.md`](../versioning/README.md) — Maintainer design notes on registry provenance and Virtual contract scope.
- [`docs/version-domains.md`](version-domains.md) — Complete generated 341-domain inventory table.
- [`docs/migrations/README.md`](migrations/README.md) — Registered one-time storage and control-plane migration runbooks.
- [Conformance and status](conformance.md) — Status ladder and profile conformance evidence.
