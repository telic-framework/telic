import Link from 'next/link';
import type { ReactNode } from 'react';
import { CommandBlock, OutputWindow } from '@/components/flow-stage';
import { Hero } from '@/components/hero';
import { LiftLink, RollLink, SiteFooter, SiteHeader, SitePill } from '@/components/site-chrome';
import { cn } from '@/offloop/cn';
import {
  DISPLAY_CARD_TITLE_CLASS,
  PAGE_INSET_X_CLASS,
  SCENE_COPY_DESCRIPTION_CLASS,
  SCENE_COPY_TITLE_CLASS,
} from '@/offloop/site-tokens';
import { Reveal } from '@/offloop/site-ui';

const threePillars = [
  {
    eyebrow: '01 · Live Evolution',
    title: 'Upgrade live systems without rewriting history.',
    body: 'Publish compatible policy, model, or subflow updates while long-running work is in flight (`latest_compatible`, canary, shadow, rollback). Completed work stays permanently pinned to its original PlanId; updates that widen effects or authority are blocked automatically.',
    command: './target/debug/telic demo evolution',
    href: '/docs/live-evolution',
    cta: 'Explore live evolution',
  },
  {
    eyebrow: '02 · Bounded Scale',
    title: 'Scale to 100k+ items with bounded memory and fair scheduling.',
    body: 'Keep massive backlogs cold behind opaque cursors, materialize only a bounded frontier, schedule across weighted runs with zero starvation, and compact finished history into Merkle-verified cold archives over one O(log N) StateRoot CAS head.',
    command: './target/debug/telic demo scale',
    href: '/docs/durable-execution#6-bounded-queries-and-large-virtual-work',
    cta: 'Explore bounded scale',
  },
  {
    eyebrow: '03 · Goal Convergence',
    title: 'Release changes only when independent verification converges.',
    body: 'Scopes declare a pure criterion, bounded retries (1..=32), and independent provider bindings so a generator can never grade its own work. Failed attempts abort with zero released mutations and pass counterexamples forward.',
    command: './target/debug/telic demo convergence',
    href: '/docs/culmination-and-manifest',
    cta: 'Explore goal convergence',
  },
];

const operations = [
  {
    name: 'scope',
    example: 'Verify an AI patch or policy update before publishing',
    use: 'Group steps, hold mutating actions until commit, and optionally gate commit on an independent criterion with bounded convergence.',
  },
  {
    name: 'call',
    example: 'Run a scorer, model, solver, or deterministic transform',
    use: 'Repeatable computation whose output is pinned to its exact PlanId and occurrence binding.',
  },
  {
    name: 'effect',
    example: 'Publish a release, update a ledger, trigger a deployment',
    use: 'An external action with an explicit policy. Lost responses become unknown and reconcile by intent_id instead of guessing.',
  },
  {
    name: 'wait',
    example: 'Pause for human review, external signal, or logical timer',
    use: 'Suspend durably without holding a worker process, then resume cleanly when an identified activation commits.',
  },
];

const learningLadder = [
  {
    level: 'Level 1 · 5 minutes',
    title: 'Run the 3 demos & your first verified flow',
    body: 'Run `telic demo` (`evolution`, `scale`, `convergence`), scaffold a starter with `telic init`, and execute inline handlers in TypeScript, Python, Rust, or Go using `LocalApp`.',
    href: '/docs/quick-start',
    cta: 'Start in 5 minutes',
  },
  {
    level: 'Level 2 · 30 minutes',
    title: 'Evolve live plans, scale virtual work & calibrate oracles',
    body: 'Adopt `latest_compatible` relinking, bounded virtual frontiers, mutant-calibrated `telic.yaml` verification gates, and `telic inspect` on SQLite stores.',
    href: '/docs/live-evolution',
    cta: 'Explore core guides',
  },
  {
    level: 'Level 3 · Deep dive',
    title: 'Audit StateRoot CAS, Z3 proofs & the RFC-2119 spec',
    body: 'Inspect the pure Rust semantic kernel, 13 machine-checked Z3 SMT safety theorems, executable bisimulation refinement, and closed version domains.',
    href: '/docs/specification',
    cta: 'Read architecture & spec',
  },
];

const bedrock = [
  {
    title: 'Honest external effects',
    body: 'Evolution and convergence stay trustworthy even when networks fail: a lost reply after dispatch becomes `unknown` and reconciles by original `intent_id` instead of blindly resending.',
    code: 'telic demo effects',
    href: '/docs/examples/hello-world',
    span: 'md:col-span-3',
  },
  {
    title: 'Stale-worker execution fences',
    body: 'Every active attempt carries a logical-clock lease and execution fence. After a takeover, late output from a superseded worker is rejected before it can corrupt state.',
    code: 'execution_fence',
    href: '/docs/durable-execution',
    span: 'md:col-span-3',
  },
  {
    title: 'Deterministic state replay',
    body: 'Retained commands, receipts, and events rebuild the exact same Run projection and digest. Missing artifacts downgrade replay availability honestly rather than fabricating history.',
    code: 'projection_digest',
    href: '/docs/concepts',
    span: 'md:col-span-2',
  },
  {
    title: 'Replaceable plugins',
    body: 'Plans name abstract operations, never vendors. SQLite, directory stores, timers, HTTP signals, object storage, and OpenTelemetry sit behind swappable plugins.',
    code: 'telic.plugin/1',
    href: '/docs/plugins',
    span: 'md:col-span-2',
  },
  {
    title: 'Machine-checked safety',
    body: 'Core effect and culmination laws are proved inductively in Z3 SMT-LIB2, guarded by a negative vacuity check, and bridged to the Rust kernel by bisimulation tests.',
    code: '13/13 Z3 obligations',
    href: '/docs/formal-verification',
    span: 'md:col-span-2',
  },
];

const verificationFacts = [
  {
    value: '13/13',
    label: 'Z3 SMT-LIB2 obligations',
    detail: 'Inductive effect & culmination theorems (unsat) plus a negative self-calibration check (sat).',
    href: '/docs/formal-verification',
  },
  {
    value: '4',
    label: 'Strongly typed SDKs',
    detail: 'TypeScript, Python, Rust, and Go with zero weak public types and identical PlanId sealing.',
    href: '/docs/sdks',
  },
  {
    value: '1..=32',
    label: 'Bounded convergence',
    detail: 'Criterion-guarded scopes abort with zero obligations and require a Satisfied witness to commit.',
    href: '/docs/culmination-and-manifest',
  },
  {
    value: '341',
    label: 'Closed version domains',
    detail: 'Every wire, persistence, binding, and receipt identity tracked in versioning/version-domains.json.',
    href: '/docs/version-contracts',
  },
];

const docPillarCards = [
  {
    title: 'Documentation',
    eyebrow: 'Start · Evolution · Scale · SDKs · Inspect',
    body: 'Run the 3 flagship demos, learn the 4 primitives, build with Layer 3 `LocalApp` in 4 languages, and inspect durable SQLite runs.',
    href: '/docs',
    cta: 'Open documentation',
  },
  {
    title: 'Verification & Plugins',
    eyebrow: 'Culmination · Oracle · Z3 SMT · Plugins',
    body: 'Declare verified scopes in concise `telic.yaml`, calibrate oracles against mutants, inspect Z3 proofs, and bind external plugins.',
    href: '/docs/culmination-and-manifest',
    cta: 'Explore verification',
  },
  {
    title: 'Specification & Reference',
    eyebrow: 'Spec · CLI · Manifest · Conformance · ADRs',
    body: 'Read the normative RFC-2119 specification, CLI & manifest reference, exact version contracts, and profile conformance ladder.',
    href: '/docs/specification',
    cta: 'Read specification',
  },
];

const container = cn('mx-auto w-full max-w-[1280px]', PAGE_INSET_X_CLASS);
const section = cn(container, 'py-16 sm:py-24 lg:py-32');
const fillCard = 'rounded-card bg-text-strong-950/[0.035]';

function SectionCopy({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <Reveal className="grid grid-cols-1 items-end gap-x-12 lg:grid-cols-[minmax(0,1fr)_365px]">
      <h2 className={cn(SCENE_COPY_TITLE_CLASS, 'max-w-[640px] text-balance')}>{title}</h2>
      {children ? <p className={cn(SCENE_COPY_DESCRIPTION_CLASS, 'lg:pb-2')}>{children}</p> : null}
    </Reveal>
  );
}

function InlineCode({ children }: { children: ReactNode }) {
  return (
    <code className="whitespace-nowrap rounded-4 bg-bg-weak-50 px-1.5 py-0.5 font-mono text-[0.88em] text-text-strong-950">
      {children}
    </code>
  );
}

export default function HomePage() {
  return (
    <div className="flex min-h-screen flex-col bg-bg-page text-text-strong-950">
      <SiteHeader />

      <main className="flex-1">
        <Hero />

        {/* The 3 Core Value Pillars */}
        <section id="three-pillars" className={section}>
          <SectionCopy title="Three capabilities built into one small kernel.">
            Ordinary workflow engines stop at durable retries. Telic is designed for systems that
            must continuously evolve, scale cleanly, and converge on verified outcomes.
          </SectionCopy>

          <div className="mt-10 grid grid-cols-1 gap-3 sm:mt-14 lg:grid-cols-3">
            {threePillars.map((pillar, i) => (
              <Reveal key={pillar.eyebrow} delay={i * 0.05} className="flex">
                <LiftLink
                  href={pillar.href}
                  className={cn(
                    fillCard,
                    'flex w-full flex-col p-7 transition-colors duration-200 ease-entrance hover:bg-text-strong-950/[0.05] sm:p-8'
                  )}
                >
                  <p className="font-mono text-[12px] text-text-soft-500">{pillar.eyebrow}</p>
                  <h3 className={cn(DISPLAY_CARD_TITLE_CLASS, 'mt-3 text-balance')}>
                    {pillar.title}
                  </h3>
                  <p className="mt-4 flex-1 text-paragraph-sm text-text-soft-500">{pillar.body}</p>
                  <code className="mt-8 block truncate font-mono text-[12px] text-text-strong-950">
                    $ {pillar.command}
                  </code>
                  <span className="mt-4 inline-flex text-label-13 text-text-strong-950 underline decoration-text-strong-950/25 underline-offset-4">
                    {pillar.cta}
                  </span>
                </LiftLink>
              </Reveal>
            ))}
          </div>

          <div className="mt-12 grid grid-cols-1 gap-x-12 gap-y-10 sm:mt-16 lg:grid-cols-[minmax(0,0.8fr)_minmax(0,1.2fr)] lg:items-start">
            <Reveal>
              <ul className="border-t border-text-strong-950/10">
                {[
                  [
                    'Why evolution breaks normal workflows',
                    'Host-language replay couples history to live code. Upgrading a long-running pipeline forces version-branching spaghetti or restarting finished work.',
                  ],
                  [
                    'How Telic evolves safely',
                    'Every Plan is content-addressed and immutable. Compatible subflow updates relink future work automatically while unsafe widening changes are refused before takeover.',
                  ],
                  [
                    'Try all 3 pillars locally',
                    'Build the CLI once and run `telic demo` (`evolution`), `telic demo scale`, and `telic demo convergence` — zero accounts, containers, or API keys.',
                  ],
                ].map(([label, text]) => (
                  <li key={label} className="border-b border-text-strong-950/10 py-5">
                    <p className="text-label-md text-text-strong-950">{label}</p>
                    <p className="mt-1.5 text-paragraph-sm text-text-soft-500">{text}</p>
                  </li>
                ))}
              </ul>
            </Reveal>
            <Reveal delay={0.06}>
              <OutputWindow
                title="telic"
                detail=" — built-in evolution demo"
                command="./target/debug/telic demo"
                lines={[
                  { text: 'Telic demo: live evolution (safe mid-flight upgrades)', strong: true },
                  { text: '' },
                  { text: 'Scenario         Evolve a live evaluation pipeline without rewriting history.' },
                  { text: '1. baseline      Sealed Plan v1 (sha256:...) with scorer policy=strict' },
                  { text: '                 In-flight & completed work stays permanently pinned to Plan v1.' },
                  { text: '2. compatible    Published scorer policy=weighted (no widened authority)' },
                  { text: '                 -> Auto-relinked Plan v2 (sha256:...) for future work.' },
                  { text: '3. widening      Attempted v3 adding reachable `audit.external_export`' },
                  { text: '                 -> BLOCKED before takeover (blocked=true); active head remains Plan v2.' },
                  { text: '' },
                  {
                    text: 'Result           History intact | Future upgraded | Unsafe widening refused',
                    strong: true,
                  },
                ]}
              />
            </Reveal>
          </div>
        </section>

        {/* Model: 4 building blocks */}
        <section className={section}>
          <div className="grid grid-cols-1 gap-x-12 gap-y-10 lg:grid-cols-[424px_minmax(0,1fr)]">
            <Reveal>
              <h2 className={cn(SCENE_COPY_TITLE_CLASS, 'text-balance')}>
                Four primitives. One portable IR.
              </h2>
              <p className={SCENE_COPY_DESCRIPTION_CLASS}>
                Every Telic program compiles to the same frozen{' '}
                <InlineCode>telic.ir/1</InlineCode> format across TypeScript, Python, Rust, Go, and{' '}
                <InlineCode>telic.yaml</InlineCode>. Separating meaning from concrete bindings is
                what makes live evolution, bounded scale, and independent verification possible.
              </p>
              <pre className="mt-8 overflow-x-auto rounded-16 bg-[var(--sem-detail-well)] px-5 py-4 font-mono text-[12.5px] leading-[22px] text-text-strong-950">
                {'Flow -> Run -> Result\n\nInside a Flow:  scope | call | effect | wait'}
              </pre>
            </Reveal>
            <Reveal delay={0.06}>
              <ul className="border-t border-text-strong-950/10">
                {operations.map((operation) => (
                  <li
                    key={operation.name}
                    className="grid grid-cols-1 gap-x-6 gap-y-1 border-b border-text-strong-950/10 py-5 sm:grid-cols-[110px_minmax(0,1fr)] sm:items-baseline"
                  >
                    <span className="font-mono text-[13px] font-medium text-text-strong-950">
                      {operation.name}
                    </span>
                    <div>
                      <p className="text-label-sm text-text-strong-950">{operation.example}</p>
                      <p className="mt-1 text-paragraph-sm text-text-soft-500">{operation.use}</p>
                    </div>
                  </li>
                ))}
              </ul>
            </Reveal>
          </div>
        </section>

        {/* Progressive disclosure: Learn at your own pace */}
        <section className={section}>
          <SectionCopy title="Learn at your own pace.">
            Start with zero-boilerplate local runs in 5 minutes; adopt live evolution, virtual
            scale, and formal verification as your system grows.
          </SectionCopy>
          <div className="mt-10 grid grid-cols-1 gap-3 sm:mt-14 lg:grid-cols-3">
            {learningLadder.map((step, i) => (
              <Reveal key={step.level} delay={i * 0.05} className="flex">
                <LiftLink
                  href={step.href}
                  className={cn(
                    fillCard,
                    'flex w-full flex-col p-7 transition-colors duration-200 ease-entrance hover:bg-text-strong-950/[0.05] sm:p-8'
                  )}
                >
                  <p className="font-mono text-[12px] text-text-soft-500">{step.level}</p>
                  <h3 className={cn(DISPLAY_CARD_TITLE_CLASS, 'mt-3 text-balance')}>{step.title}</h3>
                  <p className="mt-4 flex-1 text-paragraph-sm text-text-soft-500">{step.body}</p>
                  <span className="mt-8 inline-flex text-label-13 text-text-strong-950 underline decoration-text-strong-950/25 underline-offset-4">
                    {step.cta}
                  </span>
                </LiftLink>
              </Reveal>
            ))}
          </div>
        </section>

        {/* Soundness bedrock */}
        <section className={section}>
          <SectionCopy title="The soundness bedrock underneath.">
            Live evolution, bounded scale, and multi-attempt convergence only hold up if the
            substrate never corrupts state when workers crash or networks drop replies.
          </SectionCopy>

          <div className="mt-10 grid grid-cols-1 gap-3 sm:mt-14 md:grid-cols-6">
            {bedrock.map((item, i) => (
              <Reveal key={item.title} delay={(i % 3) * 0.05} className={cn('flex', item.span)}>
                <LiftLink
                  href={item.href}
                  className={cn(
                    fillCard,
                    'flex w-full flex-col p-7 transition-colors duration-200 ease-entrance hover:bg-text-strong-950/[0.05] focus-visible:bg-text-strong-950/[0.08] sm:p-8'
                  )}
                >
                  <h3 className={cn(DISPLAY_CARD_TITLE_CLASS, 'text-balance')}>{item.title}</h3>
                  <p className="mt-4 max-w-[460px] flex-1 text-paragraph-sm text-text-soft-500">
                    {item.body}
                  </p>
                  <code className="mt-10 block truncate font-mono text-[12.5px] text-text-strong-950">
                    {item.code}
                  </code>
                </LiftLink>
              </Reveal>
            ))}
          </div>
        </section>

        {/* Try locally */}
        <section className={section}>
          <SectionCopy title="Try all three pillars in under two minutes.">
            Build the Rust CLI once from a checkout, then run the built-in evolution, scale, and
            convergence demos or scaffold your own starter.
          </SectionCopy>
          <Reveal className="mt-10 sm:mt-14" delay={0.06}>
            <CommandBlock
              label="Clone, build the CLI, and run the built-in demos"
              commands={[
                'git clone https://github.com/telic-framework/telic.git',
                'cd telic',
                'cargo build -p telic-cli',
                './target/debug/telic demo evolution',
                './target/debug/telic demo scale',
                './target/debug/telic demo convergence',
              ]}
            />
          </Reveal>
        </section>

        {/* Machine-checked safety facts */}
        <section className={section}>
          <SectionCopy title="Verified invariants under the hood.">
            Simple on the surface, formally grounded underneath: Z3 safety proofs, strongly typed
            SDKs, and closed version domains.
          </SectionCopy>
          <div className="mt-10 grid grid-cols-1 gap-3 sm:mt-14 sm:grid-cols-2 lg:grid-cols-4">
            {verificationFacts.map((fact, i) => (
              <Reveal key={fact.label} delay={i * 0.05} className="flex">
                <LiftLink
                  href={fact.href}
                  className={cn(
                    fillCard,
                    'flex w-full flex-col p-6 transition-colors duration-200 ease-entrance hover:bg-text-strong-950/[0.05] sm:p-7'
                  )}
                >
                  <span className="font-mono text-[28px] font-medium tracking-[-0.02em] text-text-strong-950">
                    {fact.value}
                  </span>
                  <h3 className="mt-3 text-label-md text-text-strong-950">{fact.label}</h3>
                  <p className="mt-2 flex-1 text-paragraph-13 leading-[20px] text-text-soft-500">
                    {fact.detail}
                  </p>
                </LiftLink>
              </Reveal>
            ))}
          </div>
        </section>

        {/* Three documentation pillars */}
        <section className={section}>
          <SectionCopy title="Three documentation pillars, one source of truth.">
            Every guide, example, plugin doc, and specification page compiles directly from Markdown
            in the repository.
          </SectionCopy>
          <div className="mt-10 grid grid-cols-1 gap-3 sm:mt-14 lg:grid-cols-3">
            {docPillarCards.map((pillar, i) => (
              <Reveal key={pillar.title} delay={i * 0.05} className="flex">
                <LiftLink
                  href={pillar.href}
                  className={cn(
                    fillCard,
                    'flex w-full flex-col p-7 transition-colors duration-200 ease-entrance hover:bg-text-strong-950/[0.05] sm:p-8'
                  )}
                >
                  <p className="font-mono text-[11.5px] text-text-soft-500">{pillar.eyebrow}</p>
                  <h3 className={cn(DISPLAY_CARD_TITLE_CLASS, 'mt-3 text-balance')}>
                    {pillar.title}
                  </h3>
                  <p className="mt-4 flex-1 text-paragraph-sm text-text-soft-500">{pillar.body}</p>
                  <span className="mt-8 inline-flex text-label-13 text-text-strong-950 underline decoration-text-strong-950/25 underline-offset-4 group-hover:decoration-text-strong-950">
                    {pillar.cta}
                  </span>
                </LiftLink>
              </Reveal>
            ))}
          </div>
        </section>

        {/* Honest boundaries & pre-1.0 note */}
        <section className={section}>
          <SectionCopy title="Clear boundaries and project status.">
            Single-domain durable execution, virtual scale, live evolution, and culmination are
            source-implemented; distributed failover and untrusted-code sandboxing are separate
            proposed profiles.
          </SectionCopy>
          <div className="mt-10 grid grid-cols-1 gap-3 sm:mt-14 md:grid-cols-2">
            <Reveal className={cn(fillCard, 'p-7 sm:p-10')}>
              <h3 className={DISPLAY_CARD_TITLE_CLASS}>What Telic does not claim.</h3>
              <p className="mt-4 max-w-[460px] text-paragraph-sm text-text-soft-500">
                Telic is not a distributed consensus system or an untrusted-code sandbox, and a
                plain <InlineCode>call</InlineCode> is repeatable if its reply is lost — use an{' '}
                <InlineCode>effect</InlineCode> for any action that must not repeat.
              </p>
            </Reveal>
            <Reveal className={cn(fillCard, 'p-7 sm:p-10')} delay={0.06}>
              <h3 className={DISPLAY_CARD_TITLE_CLASS}>Pre-1.0 developer preview.</h3>
              <p className="mt-4 max-w-[460px] text-paragraph-sm text-text-soft-500">
                The current tree is a partial terminal candidate built from source, with no public
                release tag or package publication yet. See the{' '}
                <Link
                  href="/docs/conformance#status-ladder"
                  className="text-text-strong-950 underline underline-offset-4"
                >
                  conformance status ladder
                </Link>{' '}
                and{' '}
                <Link
                  href="/docs/roadmap"
                  className="text-text-strong-950 underline underline-offset-4"
                >
                  roadmap
                </Link>{' '}
                for exact gates.
              </p>
            </Reveal>
          </div>
        </section>

        {/* Closing */}
        <section className={cn(container, 'pt-8 sm:pt-12 lg:pt-16')}>
          <Reveal
            className={cn(
              fillCard,
              'flex flex-col items-start gap-8 p-8 sm:p-14 lg:flex-row lg:items-end lg:justify-between'
            )}
          >
            <div>
              <h2 className={cn(SCENE_COPY_TITLE_CLASS, 'max-w-[640px] text-balance')}>
                Evolve safely. Scale boundedly. Converge verifiably.
              </h2>
              <p className={SCENE_COPY_DESCRIPTION_CLASS}>
                Built for long-running evaluations, autonomous agent pipelines, and large
                multi-version workloads. Skip it for short, stateless request handlers.
              </p>
            </div>
            <div className="flex flex-wrap items-center gap-3">
              <SitePill href="/docs/quick-start">Quick start</SitePill>
              <SitePill href="/docs" variant="soft">
                Read the docs
              </SitePill>
            </div>
          </Reveal>
        </section>
      </main>

      <SiteFooter />
    </div>
  );
}
