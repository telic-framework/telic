'use client';

import { motion } from 'motion/react';
import { useState } from 'react';
import { WindowShell } from '@/offloop/browser-shell';
import { Button } from '@/offloop/button';
import { uiMotionSpring } from '@/offloop/motion';

export const flowTabs: {
  id: string;
  label: string;
  file: string;
  origin: string;
  outcome: string;
  code: string;
}[] = [
  {
    id: 'typescript',
    label: 'TypeScript',
    file: 'checkout.mjs',
    origin: 'sdk/typescript · Layer 3',
    outcome: 'Completed · 1 charge settled (0 duplicates)',
    code: `import { defineFlow, EffectProfiles, LocalApp } from "telic";

const checkout = defineFlow("checkout")
  .call("step.quote", "pricing.quote", { kind: "input" }, "quote")
  .effect("step.charge", "billing.charge", EffectProfiles.onCommit(),
          { kind: "binding", name: "quote" }, "primary")
  .finishBinding("quote");

const app = new LocalApp()
  .component("pricing.quote", (order) => ({ ...order, total_cents: 4900 }))
  .effect("billing.charge", {
    execute: (quote, ctx) => gateway.charge(quote, ctx.intentId),
    reconcile: (_quote, ctx) => gateway.lookup(ctx.intentId),
  });

const result = await app.run(checkout, { item: "pro-plan" });`,
  },
  {
    id: 'python',
    label: 'Python',
    file: 'checkout.py',
    origin: 'sdk/python · Layer 3',
    outcome: 'Completed · 1 charge settled (0 duplicates)',
    code: `from telic import EffectProfiles, LocalApp, define_flow

checkout = (
    define_flow("checkout")
    .call("step.quote", "pricing.quote", {"kind": "input"}, "quote")
    .effect("step.charge", "billing.charge", EffectProfiles.on_commit(),
            {"kind": "binding", "name": "quote"}, "primary")
    .finish_binding("quote")
)

app = LocalApp()

@app.component("pricing.quote")
def quote(order):
    return {**order, "total_cents": 4900}

app.effect("billing.charge", execute=charge_card, reconcile=lookup_charge)
result = app.run(checkout, {"item": "pro-plan"})`,
  },
  {
    id: 'rust',
    label: 'Rust',
    file: 'checkout.rs',
    origin: 'crates/telic-sdk · Layer 3',
    outcome: 'Completed · 1 charge settled (in-process)',
    code: `use telic::{LocalApp, SimpleEffectOutcome, SimpleFlow, SimpleReconcileOutcome, effect_on_commit};

let mut flow = SimpleFlow::<Order, Quote>::new("checkout");
let quote = flow.call::<Order, Quote>("step.quote", "pricing.quote", flow.input(), "quote");
flow.effect::<Quote, Receipt>("step.charge", "billing.charge", effect_on_commit(), quote.expr(), "primary");
let candidate = flow.finish_binding(&quote);

let app = LocalApp::new()
    .component::<Order, Quote, _>("pricing.quote", |o| Ok(Quote::new(o.item, 4900)))
    .effect::<Quote, Receipt, _, _>(
        "billing.charge",
        |q, intent| gateway.charge(q, intent),
        |_q, intent| gateway.lookup(intent),
    );

let result = app.run(&candidate, &Order::new("pro-plan"), "run:checkout")?;`,
  },
  {
    id: 'go',
    label: 'Go',
    file: 'checkout.go',
    origin: 'sdk/go · Layer 3',
    outcome: 'Completed · 1 charge settled (0 duplicates)',
    code: `flow, _ := telic.NewSimpleFlow[Order, Quote]("checkout")
quote := telic.SimpleCall[Order, Quote, Order, Quote](
    flow, "step.quote", "pricing.quote", flow.InputExpr(), "quote",
)
telic.SimpleEffect[Order, Quote, Quote, Receipt](
    flow, "step.charge", "billing.charge", telic.EffectProfileOnCommit(), quote.Expr(), "primary",
)
candidate := flow.FinishBinding(quote)

app := telic.NewLocalApp(telic.DiscoverCliEngine(""))
telic.RegisterLocalComponent(app, "pricing.quote", quoteHandler)
telic.RegisterLocalEffect(app, "billing.charge", chargeHandler, reconcileHandler)

result, err := telic.RunLocal(app, candidate, Order{Item: "pro-plan"}, "run:checkout")`,
  },
  {
    id: 'yaml',
    label: 'telic.yaml',
    file: 'telic.yaml',
    origin: 'telic apply · sugared manifest',
    outcome: 'Verified in 2 attempts · 0 failed mutations released',
    code: `manifest_version: "telic.manifest/1"
name: demo.convergence
flow:
  entry: verify_ledger
  components: [{ id: state_machine.propose }, { id: oracle.verify }]
  effects:    [{ id: state_machine.publish, profile: on_commit }]
  definitions:
    - id: verify_ledger
      body:
        steps:
          - id: ledger_scope
            op: scope
            convergence: { max_attempts: 4, context_bind: attempt_ctx }
            body:
              steps:
                - { id: propose, op: call, component: state_machine.propose, input: { attempt_ctx: $attempt_ctx }, bind: candidate }
                - { id: publish, op: effect, effect: state_machine.publish, occurrence: ledger-publish, input: $candidate }
              result: $candidate
            criterion:
              independent_binding: true
              steps: [{ id: verify, op: call, component: oracle.verify, input: $input, bind: verdict }]
              result: $verdict
            bind: verified
        result: $verified`,
  },
];

const VERB =
  /(\.(?:call|effect|component|finishBinding|finish_binding|run|SimpleCall|SimpleEffect|FinishBinding|RunLocal|RegisterLocalComponent|RegisterLocalEffect)(?=\())/;

function CodeLine({ line }: { line: string }) {
  if (line === '') return <div className="h-[1lh]" />;
  return (
    <div className="whitespace-pre">
      {line.split(VERB).map((part, i) =>
        i % 2 === 1 ? (
          // biome-ignore lint/suspicious/noArrayIndexKey: static split of a constant line
          <span key={i} className="font-medium text-text-strong-950">
            {part}
          </span>
        ) : (
          // biome-ignore lint/suspicious/noArrayIndexKey: static split of a constant line
          <span key={i}>{part}</span>
        )
      )}
    </div>
  );
}

/** One frame of the stage: an editor window with one language's runnable Flow and its execution summary. */
export function FlowFrame({ index, animate }: { index: number; animate: boolean }) {
  const active = flowTabs[index] ?? flowTabs[0];

  return (
    <WindowShell title={active.file} detail={` — ${active.origin}`}>
      <div className="overflow-x-auto px-4 py-4 text-left font-mono text-[12px] leading-[21px] text-text-sub-600 sm:px-6 sm:py-6 sm:text-[12.5px] sm:leading-[22px] lg:h-[404px]">
        <motion.div
          key={active.id}
          initial={animate ? { opacity: 0, y: 6 } : false}
          animate={{ opacity: 1, y: 0 }}
          transition={uiMotionSpring.quick}
          className="w-max min-w-full"
        >
          {active.code.split('\n').map((line, i) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: static lines of a constant sample
            <CodeLine key={i} line={line} />
          ))}
        </motion.div>
      </div>

      <dl className="grid grid-cols-1 border-t-[0.5px] border-stroke-soft-200 sm:grid-cols-[minmax(0,1fr)_auto_auto]">
        <div className="min-w-0 px-4 py-3 text-left sm:px-6 sm:py-4">
          <dt className="text-paragraph-xs text-text-soft-500 sm:text-paragraph-13">
            Execution outcome
          </dt>
          <dd className="no-scrollbar mt-1 overflow-x-auto whitespace-nowrap font-mono text-[12px] text-text-strong-950 sm:text-[12.5px]">
            {active.outcome}
          </dd>
        </div>
        <div className="px-4 py-3 text-left max-sm:hidden sm:px-6 sm:py-4">
          <dt className="text-paragraph-13 text-text-soft-500">Frozen IR</dt>
          <dd className="mt-1 font-mono text-[12.5px] text-text-strong-950">telic.ir/1</dd>
        </div>
        <div className="px-4 py-3 text-left max-sm:hidden sm:px-6 sm:py-4">
          <dt className="text-paragraph-13 text-text-soft-500">Runtime</dt>
          <dd className="mt-1 text-label-sm text-text-strong-950">Rust kernel</dd>
        </div>
      </dl>
    </WindowShell>
  );
}

/** A fill panel of shell commands with one Copy action, for build-from-source steps. */
export function CommandBlock({ label, commands }: { label: string; commands: string[] }) {
  const [copied, setCopied] = useState(false);

  async function handleCopy() {
    try {
      await navigator.clipboard.writeText(commands.join('\n'));
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      // Clipboard API unavailable
    }
  }

  return (
    <div className="w-full rounded-24 bg-text-strong-950/[0.035] p-2 text-left">
      <div className="flex items-center justify-between gap-x-4 px-3 pb-2 pt-1">
        <p className="text-paragraph-13 text-text-soft-500">{label}</p>
        <Button
          variant="primary"
          size="xs"
          shape="pill"
          className="w-[72px] shrink-0"
          onClick={handleCopy}
          aria-live="polite"
        >
          {copied ? 'Copied' : 'Copy'}
        </Button>
      </div>
      <div className="no-scrollbar overflow-x-auto rounded-16 bg-bg-white-0 px-4 py-3 shadow-regular-xs">
        {commands.map((command) => (
          <div key={command} className="flex items-center gap-3 py-0.5">
            <span className="select-none font-mono text-[12.5px] text-text-soft-400">$</span>
            <code className="whitespace-nowrap font-mono text-[12px] text-text-strong-950 sm:text-[12.5px]">
              {command}
            </code>
          </div>
        ))}
      </div>
    </div>
  );
}

/** A plain terminal window for real, static program output. */
export function OutputWindow({
  title,
  detail,
  command,
  lines,
}: {
  title: string;
  detail?: string;
  command: string;
  lines: { text: string; strong?: boolean }[];
}) {
  return (
    <WindowShell title={title} detail={detail}>
      <div className="overflow-x-auto px-4 py-4 text-left font-mono text-[12px] leading-[21px] sm:px-6 sm:py-6 sm:text-[12.5px] sm:leading-[22px]">
        <div className="w-max min-w-full">
          <div className="mb-3 flex items-start gap-2.5 whitespace-pre">
            <span className="select-none text-text-soft-400">$</span>
            <span className="font-medium text-text-strong-950">{command}</span>
          </div>
          {lines.map((line, i) =>
            line.text === '' ? (
              // biome-ignore lint/suspicious/noArrayIndexKey: static output lines
              <div key={i} className="h-[1lh]" />
            ) : (
              <div
                // biome-ignore lint/suspicious/noArrayIndexKey: static output lines
                key={i}
                className={`whitespace-pre ${line.strong ? 'font-medium text-text-strong-950' : 'text-text-sub-600'}`}
              >
                {line.text}
              </div>
            )
          )}
        </div>
      </div>
    </WindowShell>
  );
}
