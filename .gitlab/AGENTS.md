# GitLab Project Automation

- CI must verify the exact checked-in lockfiles and shared conformance fixture.
- The Rust engine artifact is the only semantic authority used by SDK jobs.
- Every GitLab SDK lane invokes `scripts/verify-sdk.sh` with the prebuilt Engine
  and adapter pair. That common entrypoint injects the complete conformance
  fixture set and makes the Rust SDK's missing-environment path fail closed;
  per-language CI commands must not recreate a partial environment.
- Keep jobs provider-neutral; CI validates the process test adapter only.
- Container jobs require the `docker` runner tag so a tagless shell runner
  cannot ignore the declared image and host toolchain contract.
- Public mirroring is pushed from this private source after all verification.
  The credential-free `mirror-candidate` job proposes one deterministic
  history rewrite. It runs in the exact digest-pinned Python Official Image,
  uses only repository-owned code plus the image's Git, preserves author/committer
  metadata, removes `.gitlab*` and every historical public `mirror.yml`, proves
  the public source-snapshot digest, and emits one digest-bound Git bundle.
  Candidate construction, scanning, and controller testing may not receive
  `TELIC_PUBLIC_PUSH_TOKEN`.
  The credential-free `mirror-scanner` job uses the exact digest-pinned
  Gitleaks image and scanner version. That OCI image reports `v8.24.3`; every
  scanner entrypoint uses the repository's one exact version verifier, which
  normalizes only the closed `v8.24.3`/`8.24.3` release spellings and the OCI
  smoke requires the former. It binds the actual candidate job's
  manifest, bundle digest, singleton main ref, tip, private SHA, and source
  snapshot before materializing every unique blob reachable from every
  rewritten commit, every commit metadata
  record, and every raw historical pathname. Each admitted scan record is at
  most 8 MiB; a larger blob or metadata record fails closed before Gitleaks and
  requires a separately reviewed object path. Git LFS is unsupported: every
  LFS pointer fails closed. ZIP, tar/container, and common compressed-archive
  structure also fail closed until a restricted object path binds an immutable
  digest, performs complete readback, and scans the fetched object. It runs
  clean and GitHub classic/fine-grained, npm, AWS, and private-key canaries,
  rejects every scanner
  finding, verify the candidate bundle digest, and never install or download
  executable bytes. Every scan clears config environment variables, pins an
  empty controller-created ignore file, and passes `--ignore-gitleaks-allow`;
  neither repository ignore data nor an inline `gitleaks:allow` annotation can
  suppress a finding. The pinned scanner's black box proves detection at the
  first line, lines 62189 and 62190, and the final line of a one-million-line
  record, in addition to byte-boundary and 8 MiB cases.
  ZIP rejection parses the end record, central directory, and referenced local
  headers so a prefixed/self-extracting deflated archive is rejected while
  ordinary non-ZIP data containing `PK` bytes is not misclassified. A coherent
  multi-disk end record is an unscannable ZIP even when its earlier volumes and
  local headers are absent; the black box includes a real split-volume output.
  The scanner test also proves a secret retained only in an old blob and a
  secret in commit metadata both fail. A separate digest-pinned ShellCheck image
  lints every repository-owned mirror shell script.
  Immediately before either no-op closure or mutation, the protected-ref job
  and controller must still be the current private default-branch tip. A
  nonempty current public main must exist in the candidate graph and be its
  ancestor before any remote receipt publication or remote write. A missing
  public main is a bootstrap exception only when the remote advertises no refs
  at all. A mutation then uses that previously observed public tip
  as an exact force-with-lease predecessor, authenticates with the protected masked
  `TELIC_PUBLIC_PUSH_TOKEN`, and fails rather than replacing concurrent public
  movement. The mirror App bypass admits the reviewed update past required
  status checks; it never authorizes a non-fast-forward history replacement.
  The controller captures a failed push result and still performs one
  bounded exact public-tip readback: the same source tip closes successfully,
  any other reachable tip fails, and an unavailable readback reports an
  ambiguous outcome without resending a different identity. The artifact
  receipt records the source-snapshot digest plus both history-specific SHAs;
  those SHAs are not version-registry provenance.
  The controller also writes the registered
  `telic.public-mirror-receipt/1` and constructs one deterministic annotated
  `telic-mirror/<public-source-sha>` tag carrying that exact mapping. A new
  public main and receipt tag publish atomically; the receipt ref has a
  creation-only empty predecessor lease, raw-tag readback, mirror-Integration-
  only creation ruleset, and bypass-free update/deletion ruleset. Public
  Actions receives no mirror credential and treats only this protected ref as
  the cross-system mapping carrier.
  The credentialed `mirror-public` controller runs in the same exact
  digest-pinned Python/Git image as candidate construction, but treats that
  candidate only as data. It rejects inherited Git/proxy/SSL/askpass/SSH
  controls, runs `/usr/bin/git` with an empty HOME and no system/global config,
  rejects dangerous local includes, URL rewrites, HTTP, proxy, credential,
  filter, hook, and command settings, and scopes the authorization header only
  to the canonical GitHub URL with redirects disabled. Before any public read,
  no-op, push, or receipt, current trusted source independently reruns the sole
  canonical history rewriter from the frozen private exact tip and requires the
  unpacked candidate tip to equal that complete expected Git graph. It also
  exact-matches private, candidate, and manifest source snapshots and never
  executes artifact code.
  A no-op performs a
  second exact public-tip read after the private-tip fence and before receipt.
  Production authority is disabled until the project variable is protected,
  masked, and environment-scoped only to `public-mirror`; the old wildcard
  variable must be deleted. The source-side publisher declares that exact
  environment, and candidate, scanner, ShellCheck, and controller-test jobs fail
  immediately if the token is present.
  `mirror-public` must not declare `needs`: its mirror-stage barrier waits for
  the complete Rust, four-SDK, actual-candidate scanner, ShellCheck, and
  controller-black-box verify stage. `dependencies: [mirror-candidate]` selects
  only the same immutable producing-job artifact without weakening that stage
  barrier.
  Build, Rust, TypeScript, Python, and Go validation images are digest-pinned.
  Rust components install only through the exact 1.97.1 rustup distribution,
  matching `rust-toolchain.toml` and the digest-pinned image, and are read back
  before use. pnpm executes only after its exact 11.17.0 tarball
  passes the checked-in SHA-512 and closed package-metadata checks; mutable
  global npm installation has no CI authority.
  Prefer a narrowly installed GitHub App token and rotate the private CI
  variable without ever copying it into the public snapshot.
- Merge request descriptions must state the profile boundary and any proposed or
  skipped conformance coverage.
- Run the durable campaign tests in a separate single-threaded Cargo command.
  Each case launches many sealed process occurrences; parallel cases test host
  I/O contention instead of Telic semantics and can exhaust the plugin deadline.
