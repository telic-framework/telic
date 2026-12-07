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

const statusFacts = [
  { label: 'Release tag', value: 'None' },
  { label: 'Published package', value: 'None' },
  { label: 'Deployment', value: 'None' },
  { label: 'Final full validation', value: 'Pending' },
];

const operations = [
  {
    name: 'call',
    use: 'Repeatable computation. If its response is lost before the result is recorded, it may run again.',
  },
  {
    name: 'wait',
    use: 'Suspend for a signal, a timer or typed external input, and resume when it arrives.',
  },
  {
    name: 'effect',
    use: 'An identified observation or change in the outside world, with an explicit policy for ambiguity.',
  },
  {
    name: 'scope',
    use: 'Group decisions, control when effects are released, and optionally gate the commit on a check.',
  },
];

const capabilities = [
  {
    title: 'Honest effects',
    body: 'When a response is lost after dispatch, the effect becomes unknown. Telic asks what happened to the original action instead of sending a second payment, message or deployment.',
    code: 'world outcome: unknown',
    href: '/docs/examples/hello-world',
    span: 'md:col-span-3',
  },
  {
    title: 'Stale-worker fences',
    body: 'Every attempt carries an execution fence. After another worker takes over, late output from the old one is rejected instead of committed.',
    code: 'takeover',
    href: '/docs/architecture',
    span: 'md:col-span-3',
  },
  {
    title: 'Deterministic replay',
    body: 'The retained commands, receipts and Events rebuild the same Run state and the same digest. If required data is gone, Telic says so instead of regenerating it.',
    code: 'projection_digest',
    href: '/docs/specification',
    span: 'md:col-span-2',
  },
  {
    title: 'Live evolution',
    body: 'A compatible update reaches work that has not started. Finished work keeps the Plan that produced it, and an update that needs new authority is blocked.',
    code: 'latest_compatible',
    href: '/docs/examples/durable-evaluation-campaign',
    span: 'md:col-span-2',
  },
  {
    title: 'Verified culmination',
    body: 'A scope can declare a pure criterion and up to 32 attempts. Its changes to the world are released only after an independent check is satisfied.',
    code: 'criterion · convergence',
    href: '/docs/culmination-and-manifest',
    span: 'md:col-span-2',
  },
  {
    title: 'One manifest',
    body: 'Flows, contracts, package imports and provider bindings live in one telic.yaml. The engine compiles it to the same frozen Plan format the SDKs produce.',
    code: 'telic apply telic.yaml',
    href: '/docs/culmination-and-manifest',
    span: 'md:col-span-3',
  },
  {
    title: 'Replaceable plugins',
    body: 'Plans name abstract operations, never a vendor. Stores, timers, HTTP signals, process execution, object storage and telemetry sit behind plugins you can swap.',
    code: 'telic.plugin/1',
    href: '/docs/plugins',
    span: 'md:col-span-3',
  },
];

const failures = [
  ['A command is delivered twice', 'The same command returns its original receipt.'],
  ['A worker finishes after losing ownership', 'Its output is fenced and rejected.'],
  ['A signal or timer is redelivered', 'The original activation is kept; a conflicting reuse fails.'],
  ['A scope aborts before its effects are released', 'Its unreleased changes are cancelled.'],
  ['Dispatch starts but the response is lost', 'The effect becomes unknown and is reconciled, not resent.'],
  ['Data needed for replay was removed', 'Replay availability is downgraded; nothing is silently regenerated.'],
];

const verificationFacts = [
  {
    value: '13/13',
    label: 'Z3 SMT-LIB2 obligations',
    detail: '7 inductive effect & culmination theorems (unsat) plus 1 negative self-calibration check (sat).',
    href: '/docs/formal-verification',
  },
  {
    value: '341',
    label: 'Exact-reject version domains',
    detail: 'Every wire, persistence, binding, receipt and projection identity closed in versioning/version-domains.json.',
    href: '/docs/version-contracts',
  },
  {
    value: '4',
    label: 'Official SDK languages',
    detail: 'Rust, TypeScript, Python and Go seal identical telic.ir/1 Plans over telic.engine/1.',
    href: '/docs/sdks',
  },
  {
    value: '1..=32',
    label: 'Bounded convergence',
    detail: 'Criterion-guarded scopes abort with zero obligations and require a Satisfied CulminationWitness to commit.',
    href: '/docs/culmination-and-manifest',
  },
];

const docPillarCards = [
  {
    title: 'Documentation',
    eyebrow: 'Start · Concepts · Durable · Evolution · Operations',
    body: 'Learn the mental model, trace StateRoot CAS recovery and live evolution, configure four-language SDKs, run five end-to-end examples, and diagnose EngineFailure codes.',
    href: '/docs',
    cta: 'Open documentation',
  },
  {
    title: 'Verification & Plugins',
    eyebrow: 'Culmination · Oracle · Z3 SMT · Self-hosting · Plugins',
    body: 'Declare verified scopes in telic.yaml, enforce pre-run calibration mutants and min_reach coverage, inspect Z3 proofs, and build external telic.plugin/1 subprocesses.',
    href: '/docs/culmination-and-manifest',
    cta: 'Explore verification',
  },
  {
    title: 'Specification & Reference',
    eyebrow: 'Spec · CLI · Manifest · Versions · Conformance · ADRs',
    body: 'Read the normative RFC-2119 specification, look up exact CLI commands and telic.engine/1 bounds, inspect version contracts, and review profile conformance.',
    href: '/docs/specification',
    cta: 'Read specification',
  },
];

const tryIt = [
  {
    title: 'Recover and upgrade a long run',
    detail:
      'Twelve evaluations, a worker that stops after three, a scoring update and an unsafe update. No account, model or network needed.',
    command: 'cargo run -p telic-example-durable-evaluation-campaign -- demo',
    href: '/docs/examples/durable-evaluation-campaign',
    cta: 'Evaluation campaign',
  },
  {
    title: 'Lose a response on purpose',
    detail:
      'The provider applies an action but its answer never arrives. The example reconciles the original intent rather than repeating it.',
    command: 'cargo run -p telic-example-hello-world -- Ada --unknown-once',
    href: '/docs/examples/hello-world',
    cta: 'Hello World',
  },
  {
    title: 'Gate a change on a check',
    detail:
      'A manifest whose scope publishes only after an independent oracle is satisfied, with a bounded number of attempts.',
    command: './target/debug/telic apply examples/oracle-verification/telic.yaml',
    href: '/docs/culmination-and-manifest',
    cta: 'Culmination and telic.yaml',
  },
];

const container = cn('mx-auto w-full max-w-[1280px]', PAGE_INSET_X_CLASS);
const section = cn(container, 'py-16 sm:py-24 lg:py-32');
const fillCard = 'rounded-card bg-text-strong-950/[0.035]';

/** Section copy in the hero's own shape: display title left, supporting line on its last line, right. */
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

        {/* Status band */}
        <section className={cn(container, 'pb-8 sm:pb-12')} aria-labelledby="status-title">
          <Reveal className={cn(fillCard, 'p-7 sm:p-10')}>
            <div className="grid grid-cols-1 gap-x-12 gap-y-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)]">
              <div>
                <h2 id="status-title" className={DISPLAY_CARD_TITLE_CLASS}>
                  Status: an unreleased source candidate.
                </h2>
                <p className="mt-4 max-w-[520px] text-paragraph-sm text-text-soft-500">
                  Everything on this page describes code in the repository today. It is
                  source-implemented and has passed focused test gates, but the tree is still under
                  review and its final full validation has not run. Nothing has been tagged,
                  published to a registry or deployed, so the only way to use Telic is to build it
                  from a checkout.
                </p>
                <RollLink
                  href="/docs/conformance#status-ladder"
                  label="Read the status ladder"
                  className="mt-5 text-text-strong-950"
                />
              </div>
              <dl className="grid grid-cols-2 gap-x-8 self-end">
                {statusFacts.map((fact) => (
                  <div key={fact.label} className="border-t border-text-strong-950/10 py-4">
                    <dt className="text-paragraph-13 text-text-soft-500">{fact.label}</dt>
                    <dd className="mt-1 text-label-md text-text-strong-950">{fact.value}</dd>
                  </div>
                ))}
              </dl>
            </div>
          </Reveal>
        </section>

        {/* Scenario */}
        <section className={section}>
          <SectionCopy title="An hours-long evaluation loses its worker halfway.">
            Then the team ships a better scoring policy, and after that a change that is not
            compatible with the work in flight.
          </SectionCopy>

          <div className="mt-10 grid grid-cols-1 gap-x-12 gap-y-10 sm:mt-14 lg:grid-cols-[minmax(0,0.8fr)_minmax(0,1.2fr)] lg:items-start">
            <Reveal>
              <ul className="border-t border-text-strong-950/10">
                {[
                  [
                    'Without it',
                    'You repeat expensive finished work, maintain your own recovery database, or accept results whose meaning changed mid-run.',
                  ],
                  [
                    'With Telic',
                    'Finished results are reused after the restart, the compatible update applies only to work that has not started, and the incompatible one is refused before it changes anything.',
                  ],
                  [
                    'What you can see',
                    'The tour shown here is the example’s real output. Its evaluator is deterministic, so it runs on a laptop with no credentials.',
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
                detail=" — examples/durable-evaluation-campaign"
                command="cargo run -p telic-example-durable-evaluation-campaign -- demo"
                lines={[
                  { text: 'Telic: safely upgrade a running evaluation', strong: true },
                  { text: '' },
                  { text: 'Scenario        Evaluate 12 support tickets while the scoring policy changes.' },
                  { text: '✓ Crash recovery  The worker stopped after 3 results; restart reused all 3.' },
                  { text: '✓ Safe upgrade    3 completed results kept the original policy;' },
                  { text: '                  9 future results used the update.' },
                  { text: '✓ Compatibility   An incompatible scoring update was blocked before it changed work.' },
                  { text: '✓ Outcome         12/12 finished without repeating completed evaluations.', strong: true },
                ]}
              />
            </Reveal>
          </div>
        </section>

        {/* Model */}
        <section className={section}>
          <div className="grid grid-cols-1 gap-x-12 gap-y-10 lg:grid-cols-[424px_minmax(0,1fr)]">
            <Reveal>
              <h2 className={cn(SCENE_COPY_TITLE_CLASS, 'text-balance')}>Flow, Run, Result.</h2>
              <p className={SCENE_COPY_DESCRIPTION_CLASS}>
                That is the whole public model. A Flow is the program you author, a Run is its live
                handle, and a Result is what it ends with. Four operations go inside a Flow; around
                a Run you observe, decide and change.
              </p>
              <pre className="mt-8 overflow-x-auto rounded-16 bg-[var(--sem-detail-well)] px-5 py-4 font-mono text-[12.5px] leading-[22px] text-text-strong-950">
                {'Flow -> Run -> Result\n\nInside a Flow:  call | wait | effect | scope\nOutside a Run:  observe | decide | change'}
              </pre>
            </Reveal>
            <Reveal delay={0.06}>
              <ul className="border-t border-text-strong-950/10">
                {operations.map((operation) => (
                  <li
                    key={operation.name}
                    className="grid grid-cols-1 gap-x-6 gap-y-1 border-b border-text-strong-950/10 py-5 sm:grid-cols-[120px_minmax(0,1fr)] sm:items-baseline"
                  >
                    <span className="font-mono text-[13px] font-medium text-text-strong-950">
                      {operation.name}
                    </span>
                    <span className="text-paragraph-sm text-text-soft-500">{operation.use}</span>
                  </li>
                ))}
              </ul>
              <p className="mt-6 max-w-[560px] text-paragraph-sm text-text-soft-500">
                TypeScript, Python, Rust and Go author the same frozen format. None of them
                re-implements the engine: sealing, admission and replay stay in one small Rust
                kernel.
              </p>
            </Reveal>
          </div>
        </section>

        {/* Capabilities */}
        <section className={section}>
          <SectionCopy title="Built for the failures that ordinary retries get wrong.">
            Each one maps to code and tests in the repository today.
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
          <SectionCopy title="Build it from a checkout.">
            There is no package to install yet. You need a Rust toolchain; the SDKs are used from
            the same checkout as the engine.
          </SectionCopy>
          <Reveal className="mt-10 sm:mt-14" delay={0.06}>
            <CommandBlock
              label="Clone the repository and build the engine"
              commands={[
                'git clone https://github.com/telic-framework/telic.git',
                'cd telic',
                'cargo build -p telic-cli',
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

        {/* Machine-checked safety & version authority */}
        <section className={section}>
          <SectionCopy title="Verified invariants, not best-effort conventions.">
            Safety laws are proved inductively with Z3, bridged to the Rust kernel by bisimulation
            testing, and anchored to exact version domains.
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
          <SectionCopy title="Three pillars, one repository source of truth.">
            Every guide, example, plugin doc and specification page compiles directly from Markdown
            in the repository with no second copy.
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

        {/* Limits */}
        <section className={section}>
          <SectionCopy title="What Telic does not claim.">
            The limits are part of the contract, so they are stated as plainly as the features.
          </SectionCopy>
          <div className="mt-10 grid grid-cols-1 gap-3 sm:mt-14 md:grid-cols-2">
            <Reveal className={cn(fillCard, 'p-7 sm:p-10')}>
              <h3 className={DISPLAY_CARD_TITLE_CLASS}>One domain, trusted code.</h3>
              <p className="mt-4 max-w-[460px] text-paragraph-sm text-text-soft-500">
                Telic is not a distributed consensus system and does not provide failover between
                replicas. It is not an isolation boundary for untrusted code or tenants. Both are
                separate, proposed profiles.
              </p>
            </Reveal>
            <Reveal className={cn(fillCard, 'p-7 sm:p-10')} delay={0.06}>
              <h3 className={DISPLAY_CARD_TITLE_CLASS}>No exactly-once from a provider.</h3>
              <p className="mt-4 max-w-[460px] text-paragraph-sm text-text-soft-500">
                A plain <InlineCode>call</InlineCode> may run again when its response is lost before
                the result is recorded. Use an <InlineCode>effect</InlineCode> for anything that
                must not repeat. Telic does not certify third-party provider configurations.
              </p>
            </Reveal>
          </div>
        </section>

        {/* Closing */}
        <section className={cn(container, 'pt-16 sm:pt-24 lg:pt-32')}>
          <Reveal
            className={cn(
              fillCard,
              'flex flex-col items-start gap-8 p-8 sm:p-14 lg:flex-row lg:items-end lg:justify-between'
            )}
          >
            <div>
              <h2 className={cn(SCENE_COPY_TITLE_CLASS, 'max-w-[640px] text-balance')}>
                Read it, build it, break it.
              </h2>
              <p className={SCENE_COPY_DESCRIPTION_CLASS}>
                Telic fits agent and tool workflows, long automations with signals and timers, and
                operations that need approval or safe retries. For a short pure function it is the
                wrong layer.
              </p>
            </div>
            <div className="flex flex-wrap items-center gap-3">
              <SitePill href="/docs/quick-start">Build from source</SitePill>
              <SitePill href="/docs/specification" variant="soft">
                Specification
              </SitePill>
            </div>
          </Reveal>
        </section>
      </main>

      <SiteFooter />
    </div>
  );
}
