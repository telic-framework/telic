/**
 * The documentation the site publishes.
 *
 * Pages marked `repo` are compiled straight from the repository's own Markdown
 * (see source.config.ts); the site keeps no second copy of them. Only the
 * title, description, order and URL live here.
 */
export const GITHUB_URL = 'https://github.com/telic-framework/telic';
export const GITHUB_BLOB_URL = `${GITHUB_URL}/blob/main`;

export type DocEntry = {
  /** URL under /docs. Empty string is the docs index. */
  slug: string;
  title: string;
  description: string;
  /** Path from the repository root, for pages sourced from the repository. */
  repo?: string;
};

export type DocGroup = { title: string; pages: DocEntry[] };

export const docGroups: DocGroup[] = [
  {
    title: 'Start here',
    pages: [
      {
        slug: '',
        title: 'Overview',
        description: 'What Telic is for, what the current source tree supports, and where to read next.',
      },
      {
        slug: 'quick-start',
        title: 'Quick start',
        description: 'Build the engine from a source checkout and watch a long evaluation survive a crash and an upgrade.',
      },
    ],
  },
  {
    title: 'Concepts',
    pages: [
      {
        slug: 'concepts',
        title: 'Core concepts',
        description: 'The mental model: Flow/Run/Result, VEC, honest effects, execution bindings, convergence and live evolution.',
        repo: 'docs/concepts.md',
      },
      {
        slug: 'glossary',
        title: 'Glossary',
        description: 'Canonical definitions for Telic’s normative terms, artifacts, receipts and status vocabulary.',
        repo: 'docs/glossary.md',
      },
      {
        slug: 'architecture',
        title: 'Architecture',
        description: 'The trust boundary, the compiler and runtime split, plugins and durable storage interfaces.',
        repo: 'docs/architecture.md',
      },
      {
        slug: 'research-landscape',
        title: 'Research landscape',
        description: 'How Telic relates to maintained execution systems and standards, and where it differs on purpose.',
        repo: 'docs/research-landscape.md',
      },
    ],
  },
  {
    title: 'Guides',
    pages: [
      {
        slug: 'sdks',
        title: 'SDKs and multi-language integration',
        description: 'Authoring telic.ir/1 and calling DurableEngine from Rust, TypeScript, Python and Go, with capability parity.',
        repo: 'docs/sdks.md',
      },
      {
        slug: 'culmination-and-manifest',
        title: 'Culmination and telic.yaml',
        description: 'Verified scopes, bounded convergence, the declarative manifest and telic apply.',
        repo: 'docs/culmination-and-manifest.md',
      },
      {
        slug: 'oracle-and-calibration',
        title: 'Oracle verification and calibration',
        description: 'Reference Oracle laws, fingerprint-preserving shrinking, min_reach coverage and pre-run calibration mutants.',
        repo: 'docs/oracle-and-calibration.md',
      },
      {
        slug: 'building-plugins',
        title: 'Building and binding plugins',
        description: 'Implementing external telic.plugin/1 subprocess providers, telic plugin-serve and independent bindings.',
        repo: 'docs/building-plugins.md',
      },
      {
        slug: 'plugins',
        title: 'Official plugins',
        description: 'The adapters in the source tree, what each guarantees, and where each stops.',
        repo: 'docs/plugins.md',
      },
      {
        slug: 'formal-verification',
        title: 'Formal verification',
        description: 'The SMT proofs of the effect and culmination laws and how they are tied to the kernel.',
        repo: 'docs/formal-verification.md',
      },
      {
        slug: 'self-hosting',
        title: 'Self-hosting Telic',
        description: 'Telic checking changes to its own kernel through culmination and formal gates.',
        repo: 'docs/self-hosting.md',
      },
    ],
  },
  {
    title: 'Examples',
    pages: [
      {
        slug: 'examples/hello-world',
        title: 'Hello World',
        description: 'A complete code-first Flow, its plugin, and an ambiguous effect reconciled instead of repeated.',
        repo: 'examples/hello-world/README.md',
      },
      {
        slug: 'examples/durable-evaluation-campaign',
        title: 'Durable evaluation campaign',
        description: 'A long evaluation that loses its worker and changes its scoring policy mid-run.',
        repo: 'examples/durable-evaluation-campaign/README.md',
      },
      {
        slug: 'examples/oracle-verification',
        title: 'Oracle verification',
        description: 'A minimal telic.yaml scope gated by calibration mutants, min_reach and an independent Oracle.',
        repo: 'examples/oracle-verification/README.md',
      },
      {
        slug: 'examples/verifiable-coding-agent',
        title: 'Verifiable coding agent',
        description: 'A bounded propose-and-verify coding scope with zero-write rejection and SQLite replay.',
        repo: 'examples/verifiable-coding-agent/README.md',
      },
      {
        slug: 'examples/live-worktree-self-hosting',
        title: 'Live worktree self-hosting',
        description: 'Two external telic plugin-serve subprocesses verifying edits in detached Git worktrees via ./verify.sh.',
        repo: 'examples/live-worktree-self-hosting/README.md',
      },
    ],
  },
  {
    title: 'Reference',
    pages: [
      {
        slug: 'specification',
        title: 'Semantic specification',
        description: 'The normative definition of Plans, Commands, scopes, effects, bindings and replay.',
        repo: 'docs/specification.md',
      },
      {
        slug: 'cli-and-manifest-reference',
        title: 'CLI and manifest reference',
        description: 'Exact telic subcommands, telic.engine/1 RPC envelopes, telic.manifest/1 schemas and apply reports.',
        repo: 'docs/cli-and-manifest-reference.md',
      },
      {
        slug: 'version-contracts',
        title: 'Version contracts and compatibility',
        description: 'Exact-reject protocol domains, SemVer package imports, source-snapshot provenance and migrations.',
        repo: 'docs/version-contracts.md',
      },
      {
        slug: 'conformance',
        title: 'Conformance and status',
        description: 'What each profile claims today, the status ladder, and the fault cases behind the claims.',
        repo: 'docs/conformance.md',
      },
      {
        slug: 'roadmap',
        title: 'Roadmap',
        description: 'The maintainers’ profile-by-profile plan and the gates each profile must pass.',
        repo: 'docs/roadmap.md',
      },
      {
        slug: 'testing',
        title: 'Testing and verification',
        description: 'Independent evidence families, execution classes and how the test harness routes changes.',
        repo: 'docs/testing.md',
      },
    ],
  },
  {
    title: 'Decisions & Governance',
    pages: [
      {
        slug: 'decisions/0001-small-rust-kernel',
        title: 'ADR 0001: A small Rust kernel',
        description: 'Why the authoritative kernel is small and Rust-first.',
        repo: 'docs/decisions/0001-small-rust-kernel.md',
      },
      {
        slug: 'decisions/0002-mlir-outside-core',
        title: 'ADR 0002: MLIR outside the core',
        description: 'Why MLIR stays outside the runtime core.',
        repo: 'docs/decisions/0002-mlir-outside-core.md',
      },
      {
        slug: 'decisions/0003-provider-neutral-profile-crates',
        title: 'ADR 0003: Provider-neutral profile crates',
        description: 'Why durable, virtual-work and evolution semantics are separate crates outside the kernel.',
        repo: 'docs/decisions/0003-provider-neutral-profile-crates.md',
      },
      {
        slug: 'decisions/0004-use-mature-mechanisms-below-semantics',
        title: 'ADR 0004: Mature mechanisms below semantics',
        description: 'Why general mechanisms come from maintained libraries behind explicit interfaces.',
        repo: 'docs/decisions/0004-use-mature-mechanisms-below-semantics.md',
      },
      {
        slug: 'contributing-docs',
        title: 'Documentation architecture & contributing',
        description: 'How Telic organizes docs, enforces status labels, compiles the site from source and gates changes.',
        repo: 'docs/contributing-docs.md',
      },
    ],
  },
];

export const docEntries: DocEntry[] = docGroups.flatMap((group) => group.pages);

/** Repository path -> entry, for pages compiled from the repository. */
export const repoDocs = new Map(
  docEntries.filter((entry) => entry.repo).map((entry) => [entry.repo as string, entry])
);

export function docUrl(slug: string): string {
  return slug ? `/docs/${slug}` : '/docs';
}
