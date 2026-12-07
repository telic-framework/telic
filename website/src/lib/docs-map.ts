/**
 * The documentation the site publishes.
 *
 * Pages marked `repo` are compiled straight from the repository's own Markdown
 * (see source.config.ts); the site keeps no second copy of them. Only the
 * title, description, status badge, pillar/group order and URL live here.
 */
export const GITHUB_URL = 'https://github.com/telic-framework/telic';
export const GITHUB_BLOB_URL = `${GITHUB_URL}/blob/main`;
export const SITE_URL = 'https://telic-seven.vercel.app';

export type DocStatus =
  | 'implemented'
  | 'partial'
  | 'normative'
  | 'example'
  | 'governance';

export const DOC_STATUS_LABELS: Record<DocStatus, string> = {
  implemented: 'Implemented',
  partial: 'Partial candidate',
  normative: 'Normative spec',
  example: 'Runnable example',
  governance: 'Governance & ADR',
};

export type DocEntry = {
  /** URL under /docs. Empty string is the docs index. */
  slug: string;
  title: string;
  description: string;
  /** High-level status aligned with the Conformance status ladder. */
  status: DocStatus;
  /** Path from the repository root, for pages sourced from the repository. */
  repo?: string;
};

export type DocGroup = { title: string; pages: DocEntry[] };

export type DocPillar = {
  id: string;
  title: string;
  description: string;
  href: string;
  groups: DocGroup[];
};

export const docPillars: DocPillar[] = [
  {
    id: 'documentation',
    title: 'Documentation',
    description: 'Concepts, durable execution, live evolution, SDKs, examples, operations and troubleshooting.',
    href: '/docs',
    groups: [
      {
        title: 'Start here',
        pages: [
          {
            slug: '',
            title: 'Overview',
            description: 'What Telic is for, what the current source tree supports, and where to read next.',
            status: 'partial',
          },
          {
            slug: 'quick-start',
            title: 'Quick start',
            description: 'Build the engine from a source checkout, run crash recovery and seal one Flow across four languages.',
            status: 'implemented',
          },
        ],
      },
      {
        title: 'Core concepts',
        pages: [
          {
            slug: 'concepts',
            title: 'Core concepts',
            description: 'The mental model: Flow/Run/Result, VEC, honest effects, execution bindings, convergence and live evolution.',
            status: 'partial',
            repo: 'docs/concepts.md',
          },
          {
            slug: 'glossary',
            title: 'Glossary',
            description: 'Canonical definitions for Telic’s normative terms, artifacts, receipts and status vocabulary.',
            status: 'implemented',
            repo: 'docs/glossary.md',
          },
          {
            slug: 'architecture',
            title: 'Architecture',
            description: 'The trust boundary, the compiler and runtime split, plugins and durable storage interfaces.',
            status: 'partial',
            repo: 'docs/architecture.md',
          },
          {
            slug: 'research-landscape',
            title: 'Research landscape',
            description: 'How Telic relates to maintained execution systems and standards, and where it differs on purpose.',
            status: 'implemented',
            repo: 'docs/research-landscape.md',
          },
        ],
      },
      {
        title: 'Core guides',
        pages: [
          {
            slug: 'durable-execution',
            title: 'Durable execution & recovery',
            description: 'StateRoot CAS, issued logical Clock claims, explicit takeover, waits, outbox policies and virtual work.',
            status: 'partial',
            repo: 'docs/durable-execution.md',
          },
          {
            slug: 'live-evolution',
            title: 'Live evolution & safe upgrades',
            description: 'Transitive latest_compatible relinking, no-widening admission, canary/shadow rollouts and quiescence migration.',
            status: 'partial',
            repo: 'docs/live-evolution.md',
          },
          {
            slug: 'sdks',
            title: 'SDKs & multi-language integration',
            description: 'Authoring telic.ir/1, strongly typed Layer 2 facades, dynamic payload boundaries and DurableEngine across Rust, TypeScript, Python and Go.',
            status: 'partial',
            repo: 'docs/sdks.md',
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
            status: 'example',
            repo: 'examples/hello-world/README.md',
          },
          {
            slug: 'examples/durable-evaluation-campaign',
            title: 'Durable evaluation campaign',
            description: 'A long evaluation that loses its worker and changes its scoring policy mid-run.',
            status: 'example',
            repo: 'examples/durable-evaluation-campaign/README.md',
          },
          {
            slug: 'examples/oracle-verification',
            title: 'Oracle verification',
            description: 'A minimal telic.yaml scope gated by calibration mutants, min_reach and an independent Oracle.',
            status: 'example',
            repo: 'examples/oracle-verification/README.md',
          },
          {
            slug: 'examples/verifiable-coding-agent',
            title: 'Verifiable coding agent',
            description: 'A bounded propose-and-verify coding scope with zero-write rejection and SQLite replay.',
            status: 'example',
            repo: 'examples/verifiable-coding-agent/README.md',
          },
          {
            slug: 'examples/live-worktree-self-hosting',
            title: 'Live worktree self-hosting',
            description: 'Two external telic plugin-serve subprocesses verifying edits in detached Git worktrees via ./verify.sh.',
            status: 'example',
            repo: 'examples/live-worktree-self-hosting/README.md',
          },
        ],
      },
      {
        title: 'Operations & troubleshooting',
        pages: [
          {
            slug: 'operations',
            title: 'Operations & single-domain setup',
            description: 'SQLite vs DirectoryStore, Clock persistence, HTTP/Timer activation, offline compaction and OTLP observability.',
            status: 'partial',
            repo: 'docs/operations-and-deployment.md',
          },
          {
            slug: 'troubleshooting',
            title: 'Troubleshooting & diagnostics',
            description: 'EngineFailure categories, retry dispositions, unknown_world_outcome reconciliation and telic apply recovery.',
            status: 'implemented',
            repo: 'docs/troubleshooting.md',
          },
        ],
      },
    ],
  },
  {
    id: 'verification-and-plugins',
    title: 'Verification & Plugins',
    description: 'Culmination scopes, telic.yaml manifests, Oracle calibration, Z3 SMT proofs, self-hosting and plugins.',
    href: '/docs/culmination-and-manifest',
    groups: [
      {
        title: 'Culmination & manifests',
        pages: [
          {
            slug: 'culmination-and-manifest',
            title: 'Culmination and telic.yaml',
            description: 'Verified scopes, bounded convergence, the declarative manifest and telic apply.',
            status: 'implemented',
            repo: 'docs/culmination-and-manifest.md',
          },
          {
            slug: 'oracle-and-calibration',
            title: 'Oracle verification & calibration',
            description: 'Reference Oracle laws, fingerprint-preserving shrinking, min_reach coverage and pre-run calibration mutants.',
            status: 'implemented',
            repo: 'docs/oracle-and-calibration.md',
          },
        ],
      },
      {
        title: 'Formal proofs & self-hosting',
        pages: [
          {
            slug: 'formal-verification',
            title: 'Formal verification',
            description: 'The SMT proofs of the effect and culmination laws and how they are tied to the kernel.',
            status: 'implemented',
            repo: 'docs/formal-verification.md',
          },
          {
            slug: 'self-hosting',
            title: 'Self-hosting Telic',
            description: 'Telic checking changes to its own kernel through culmination and formal gates.',
            status: 'implemented',
            repo: 'docs/self-hosting.md',
          },
        ],
      },
      {
        title: 'Plugins & adapters',
        pages: [
          {
            slug: 'building-plugins',
            title: 'Building & binding plugins',
            description: 'Implementing external telic.plugin/1 subprocess providers, telic plugin-serve and independent bindings.',
            status: 'implemented',
            repo: 'docs/building-plugins.md',
          },
          {
            slug: 'plugins',
            title: 'Official plugins',
            description: 'The adapters in the source tree, what each guarantees, and where each stops.',
            status: 'implemented',
            repo: 'docs/plugins.md',
          },
        ],
      },
    ],
  },
  {
    id: 'specification-and-reference',
    title: 'Specification & Reference',
    description: 'Normative semantics, CLI and manifest schemas, 341 version domains, conformance status, testing and ADRs.',
    href: '/docs/specification',
    groups: [
      {
        title: 'Normative & API reference',
        pages: [
          {
            slug: 'specification',
            title: 'Semantic specification',
            description: 'The normative definition of Plans, Commands, scopes, effects, bindings and replay.',
            status: 'normative',
            repo: 'docs/specification.md',
          },
          {
            slug: 'cli-and-manifest-reference',
            title: 'CLI & manifest reference',
            description: 'Exact telic subcommands, telic.engine/1 RPC envelopes, telic.manifest/1 schemas and apply reports.',
            status: 'implemented',
            repo: 'docs/cli-and-manifest-reference.md',
          },
          {
            slug: 'version-contracts',
            title: 'Version contracts & compatibility',
            description: 'Exact-reject protocol domains, SemVer package imports, source-snapshot provenance and migrations.',
            status: 'implemented',
            repo: 'docs/version-contracts.md',
          },
        ],
      },
      {
        title: 'Status & verification',
        pages: [
          {
            slug: 'conformance',
            title: 'Conformance and status',
            description: 'What each profile claims today, the status ladder, and the fault cases behind the claims.',
            status: 'partial',
            repo: 'docs/conformance.md',
          },
          {
            slug: 'testing',
            title: 'Testing and verification',
            description: 'Independent evidence families, execution classes and how the test harness routes changes.',
            status: 'partial',
            repo: 'docs/testing.md',
          },
          {
            slug: 'roadmap',
            title: 'Roadmap',
            description: 'The maintainers’ profile-by-profile plan and the gates each profile must pass.',
            status: 'partial',
            repo: 'docs/roadmap.md',
          },
        ],
      },
      {
        title: 'Decisions & governance',
        pages: [
          {
            slug: 'decisions/0001-small-rust-kernel',
            title: 'ADR 0001: A small Rust kernel',
            description: 'Why the authoritative kernel is small and Rust-first.',
            status: 'governance',
            repo: 'docs/decisions/0001-small-rust-kernel.md',
          },
          {
            slug: 'decisions/0002-mlir-outside-core',
            title: 'ADR 0002: MLIR outside the core',
            description: 'Why MLIR stays outside the runtime core.',
            status: 'governance',
            repo: 'docs/decisions/0002-mlir-outside-core.md',
          },
          {
            slug: 'decisions/0003-provider-neutral-profile-crates',
            title: 'ADR 0003: Provider-neutral profile crates',
            description: 'Why durable, virtual-work and evolution semantics are separate crates outside the kernel.',
            status: 'governance',
            repo: 'docs/decisions/0003-provider-neutral-profile-crates.md',
          },
          {
            slug: 'decisions/0004-use-mature-mechanisms-below-semantics',
            title: 'ADR 0004: Mature mechanisms below semantics',
            description: 'Why general mechanisms come from maintained libraries behind explicit interfaces.',
            status: 'governance',
            repo: 'docs/decisions/0004-use-mature-mechanisms-below-semantics.md',
          },
          {
            slug: 'contributing-docs',
            title: 'Documentation architecture & contributing',
            description: 'How Telic organizes docs, enforces status labels, compiles the site from source and gates changes.',
            status: 'governance',
            repo: 'docs/contributing-docs.md',
          },
        ],
      },
    ],
  },
];

export const docGroups: DocGroup[] = docPillars.flatMap((pillar) => pillar.groups);

export const docEntries: DocEntry[] = docGroups.flatMap((group) => group.pages);

/** Repository path -> entry, for pages compiled from the repository. */
export const repoDocs = new Map(
  docEntries.filter((entry) => entry.repo).map((entry) => [entry.repo as string, entry])
);

/** Slug -> { entry, pillar } lookup for page headers and breadcrumbs. */
export const docEntryMeta = new Map(
  docPillars.flatMap((pillar) =>
    pillar.groups.flatMap((group) =>
      group.pages.map((entry) => [entry.slug, { entry, pillar, group }] as const)
    )
  )
);

export function docUrl(slug: string): string {
  return slug ? `/docs/${slug}` : '/docs';
}
