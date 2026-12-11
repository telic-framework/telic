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

const operations = [
  {
    name: 'call',
    example: 'Quote a price, call an LLM, transform data',
    use: 'Repeatable work. If a response is lost before checkpointing, Telic can safely run it again.',
  },
  {
    name: 'effect',
    example: 'Charge a card, deploy code, send an email',
    use: 'An external action with an explicit policy. A lost response becomes unknown and is reconciled — never blindly resent.',
  },
  {
    name: 'wait',
    example: 'Wait for human approval, webhook, or timer',
    use: 'Suspend durably without holding a worker process, then resume cleanly when the signal arrives.',
  },
  {
    name: 'scope',
    example: 'Verify an AI patch before pushing to main',
    use: 'Group steps, hold mutating effects until commit, and optionally gate commit on an independent check with bounded retries.',
  },
];

const learningLadder = [
  {
    level: 'Level 1 · 5 minutes',
    title: 'Run your first honest workflow',
    body: 'Try `telic demo`, scaffold a starter with `telic init`, and run inline handlers in TypeScript, Python, Rust, or Go using LocalApp — zero boilerplate schemas or custom plugins.',
    href: '/docs/quick-start',
    cta: 'Start in 5 minutes',
  },
  {
    level: 'Level 2 · 30 minutes',
    title: 'Add reconciliation & verification gates',
    body: 'Learn how `unknown -> reconcile` prevents duplicate side effects, how `wait` handles human approvals, and how `scope + criterion` keeps AI agents from shipping broken changes.',
    href: '/docs/culmination-and-manifest',
    cta: 'Explore guides',
  },
  {
    level: 'Level 3 · Deep dive',
    title: 'Inspect the kernel, evolution & proofs',
    body: 'Dive into authenticated StateRoot CAS, live `latest_compatible` upgrades, bounded million-item virtual scheduling, and 13 machine-checked Z3 SMT safety theorems.',
    href: '/docs/specification',
    cta: 'Read architecture & spec',
  },
];

const capabilities = [
  {
    title: 'Honest effects',
    body: 'When a response is lost after dispatch, the effect becomes unknown. Telic checks what happened to the original action instead of sending a second payment, message, or deployment.',
    code: 'unknown -> reconcile',
    href: '/docs/examples/hello-world',
    span: 'md:col-span-3',
  },
  {
    title: 'Verified culmination',
    body: 'A scope can require an independent check and up to 32 attempts. Mutating actions are released only after a verified witness passes — failed attempts release zero mutations.',
    code: 'criterion · convergence',
    href: '/docs/culmination-and-manifest',
    span: 'md:col-span-3',
  },
  {
    title: 'Stale-worker fences',
    body: 'Every attempt carries an execution fence. After another worker takes over an expired run, late output from the old worker is rejected instead of overwriting state.',
    code: 'execution_fence',
    href: '/docs/durable-execution',
    span: 'md:col-span-2',
  },
  {
    title: 'Live upgrades',
    body: 'Compatible updates apply to new work while finished work keeps its original Plan. An update that widens required permissions or effects is blocked before taking over.',
    code: 'latest_compatible',
    href: '/docs/live-evolution',
    span: 'md:col-span-2',
  },
  {
    title: 'Deterministic replay',
    body: 'Retained commands, receipts, and events rebuild the exact same Run state and digest. If required artifacts were removed, Telic reports that honestly instead of regenerating them.',
    code: 'projection_digest',
    href: '/docs/concepts',
    span: 'md:col-span-2',
  },
  {
    title: 'Zero-boilerplate local DX',
    body: 'Start with `defineFlow` and `LocalApp` in TypeScript, Python, Rust, or Go — or concise sugared `telic.yaml`. Drop down to explicit Layer 1/2 contracts only when you need them.',
    code: 'LocalApp · telic init',
    href: '/docs/sdks',
    span: 'md:col-span-3',
  },
  {
    title: 'Replaceable plugins',
    body: 'Plans name abstract operations, never a vendor. SQLite, directory stores, timers, HTTP signals, object storage, and OpenTelemetry sit behind swappable plugins.',
    code: 'telic.plugin/1',
    href: '/docs/plugins',
    span: 'md:col-span-3',
  },
];

const failures = [
  ['Payment times out after sending', 'Marked unknown and reconciled by original intent_id — never charged twice.'],
  ['AI agent proposes a broken fix', 'Scope aborts with 0 released mutations and feeds counterexamples to the next attempt.'],
  ['Worker crashes halfway through', 'Restart resumes from durable state without repeating completed steps.'],
  ['Old worker finishes after takeover', 'Its execution fence is stale, so its late output is rejected before commit.'],
  ['Signal or timer arrives twice', 'Delivery carries a stable activation ID; duplicates are idempotent.'],
  ['Code upgrades mid-run', 'Completed work keeps its original Plan; incompatible changes fail closed.'],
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
    eyebrow: 'Start · Concepts · Durable · Evolution · SDKs',
    body: 'Follow the 5-minute quick start, learn the 4 primitives, run LocalApp in 4 languages, and inspect persisted runs with `telic inspect`.',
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

const tryIt = [
  {
    title: 'Lose a response, charge once',
    detail:
      'Simulates a dropped payment gateway response right after dispatch and reconciles the original intent without double-charging.',
    command: './target/debug/telic demo',
    href: '/docs/quick-start',
    cta: 'Quick start',
  },
  {
    title: 'Scaffold and run a verified flow',
    detail:
      'Creates a concise sugared telic.yaml gated by an independent oracle criterion and runs it immediately.',
    command: './target/debug/telic init my-flow && ./target/debug/telic apply my-flow/telic.yaml',
    href: '/docs/culmination-and-manifest',
    cta: 'Manifest & culmination',
  },
  {
    title: 'Crash recovery & live upgrade tour',
    detail:
      'Evaluates 12 tickets, kills the worker after 3, ships a compatible policy upgrade, and blocks an incompatible one.',
    command: 'cargo run -p telic-example-durable-evaluation-campaign -- demo',
    href: '/docs/examples/durable-evaluation-campaign',
    cta: 'Evaluation campaign',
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

        {/* See it in 60 seconds */}
        <section id="see-in-60s" className={section}>
          <SectionCopy title="See it in 60 seconds: a dropped response that does not double-charge.">
            One command, no accounts or containers. Telic drops a payment response on purpose and
            reconciles the original intent instead of retrying blindly.
          </SectionCopy>

          <div className="mt-10 grid grid-cols-1 gap-x-12 gap-y-10 sm:mt-14 lg:grid-cols-[minmax(0,0.8fr)_minmax(0,1.2fr)] lg:items-start">
            <Reveal>
              <ul className="border-t border-text-strong-950/10">
                {[
                  [
                    'With naive retries',
                    'The payment succeeds on the gateway, the network drops the reply, the worker retries, and the customer is charged twice.',
                  ],
                  [
                    'With Telic',
                    'The lost reply becomes `unknown`. Telic keeps the exact `intent_id` and runs `reconcile` to confirm the charge already succeeded — total charges: 1.',
                  ],
                  [
                    'Try both built-in demos',
                    'Run `telic demo` for honest-effect reconciliation or `telic demo convergence` for oracle-gated AI/state-machine verification.',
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
                detail=" — built-in demo"
                command="./target/debug/telic demo"
                lines={[
                  { text: 'Telic demo: crash-reconcile (honest external effects)', strong: true },
                  { text: '' },
                  { text: 'Scenario         Charge $49.00 for pro-plan; drop the gateway response after dispatch.' },
                  { text: '1. call          pricing.quote -> $49.00 USD' },
                  { text: '2. effect        billing.charge dispatched (intent sha256:9f2a...)' },
                  { text: '   ! response    network response lost -> marked UNKNOWN (NOT blindly resent)' },
                  { text: '3. reconcile     queried original intent -> ResolvedApplied (ch_demo_1)' },
                  { text: '' },
                  { text: 'Naive retry      Would charge the card 2 times ($98.00).' },
                  {
                    text: 'Telic result     Charges applied: 1 | Reconciliations: 1 | Settlement: settled',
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
                Four primitives. Nothing else to memorize.
              </h2>
              <p className={SCENE_COPY_DESCRIPTION_CLASS}>
                Every Telic program is a Flow made from four operations. Start with{' '}
                <InlineCode>call</InlineCode> and <InlineCode>effect</InlineCode>; add{' '}
                <InlineCode>wait</InlineCode> and <InlineCode>scope</InlineCode> only when you need
                approvals or verification gates.
              </p>
              <pre className="mt-8 overflow-x-auto rounded-16 bg-[var(--sem-detail-well)] px-5 py-4 font-mono text-[12.5px] leading-[22px] text-text-strong-950">
                {'Flow -> Run -> Result\n\nInside a Flow:  call | effect | wait | scope'}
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
            You do not need to read a formal specification or write custom plugins to start. Begin
            at Level 1 and go deeper only when your system needs it.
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

        {/* Capabilities */}
        <section className={section}>
          <SectionCopy title="Built for the failures that ordinary retries get wrong.">
            Every guarantee below is implemented and tested in the repository today.
          </SectionCopy>

          <div className="mt-10 grid grid-cols-1 gap-3 sm:mt-14 md:grid-cols-6">
            {capabilities.map((c, i) => (
              <Reveal key={c.title} delay={(i % 3) * 0.05} className={cn('flex', c.span)}>
                <LiftLink
                  href={c.href}
                  className={cn(
                    fillCard,
                    'flex w-full flex-col p-7 transition-colors duration-200 ease-entrance hover:bg-text-strong-950/[0.05] focus-visible:bg-text-strong-950/[0.08] sm:p-8'
                  )}
                >
                  <h3 className={cn(DISPLAY_CARD_TITLE_CLASS, 'text-balance')}>{c.title}</h3>
                  <p className="mt-4 max-w-[460px] flex-1 text-paragraph-sm text-text-soft-500">
                    {c.body}
                  </p>
                  <code className="mt-10 block truncate font-mono text-[12.5px] text-text-strong-950">
                    {c.code}
                  </code>
                </LiftLink>
              </Reveal>
            ))}
          </div>
        </section>

        {/* Failure handling */}
        <section className={section}>
          <div className="grid grid-cols-1 gap-x-12 gap-y-10 lg:grid-cols-[424px_minmax(0,1fr)]">
            <Reveal>
              <h2 className={cn(SCENE_COPY_TITLE_CLASS, 'text-balance')}>
                What happens when it goes wrong.
              </h2>
              <p className={SCENE_COPY_DESCRIPTION_CLASS}>
                A timeout after dispatch does not tell you whether the world changed. Telic records
                that honestly and keeps the question attached to the original action.
              </p>
            </Reveal>
            <Reveal delay={0.06}>
              <dl className="border-t border-text-strong-950/10">
                {failures.map(([situation, behaviour]) => (
                  <div
                    key={situation}
                    className="grid grid-cols-1 gap-x-8 gap-y-1 border-b border-text-strong-950/10 py-5 sm:grid-cols-2 sm:items-baseline"
                  >
                    <dt className="text-label-md text-text-strong-950">{situation}</dt>
                    <dd className="text-paragraph-sm text-text-soft-500">{behaviour}</dd>
                  </div>
                ))}
              </dl>
            </Reveal>
          </div>
        </section>

        {/* Build from source */}
        <section className={section}>
          <SectionCopy title="Try it locally in under two minutes.">
            Pre-1.0 preview — build the Rust CLI once from a checkout, then run demos, scaffold a
            starter, or connect any of the four language SDKs.
          </SectionCopy>
          <Reveal className="mt-10 sm:mt-14" delay={0.06}>
            <CommandBlock
              label="Clone, build the CLI, and run the crash-reconcile demo"
              commands={[
                'git clone https://github.com/telic-framework/telic.git',
                'cd telic',
                'cargo build -p telic-cli',
                './target/debug/telic demo',
              ]}
            />
          </Reveal>

          <div className="mt-14 grid grid-cols-1 gap-x-8 gap-y-10 sm:mt-20 lg:grid-cols-3">
            {tryIt.map((item, i) => (
              <Reveal
                key={item.title}
                delay={i * 0.05}
                className="flex flex-col border-t border-text-strong-950/10 pt-6"
              >
                <h3 className="text-title-h6 text-text-strong-950">{item.title}</h3>
                <p className="mt-2 max-w-[360px] flex-1 text-paragraph-sm text-text-soft-500">
                  {item.detail}
                </p>
                <code className="no-scrollbar mt-6 block overflow-x-auto whitespace-nowrap font-mono text-[12.5px] text-text-strong-950">
                  {item.command}
                </code>
                <RollLink
                  href={item.href}
                  label={item.cta}
                  className="mt-5 self-start text-text-strong-950"
                />
              </Reveal>
            ))}
          </div>
        </section>

        {/* Machine-checked safety */}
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
            Single-domain durable execution is source-implemented; distributed failover and
            untrusted-code sandboxing are separate proposed profiles.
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
                Try the demo, then build your first flow.
              </h2>
              <p className={SCENE_COPY_DESCRIPTION_CLASS}>
                Ideal for AI agents with real-world tools, billing/deployment workflows, and
                long-running approvals. Skip it for short, stateless request handlers.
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
