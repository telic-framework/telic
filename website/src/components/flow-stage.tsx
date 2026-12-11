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
    file: 'release.mjs',
    origin: 'sdk/typescript · Layer 3',
    outcome: 'Attempt 1 rejected (0 mutations) -> Attempt 2 verified & published',
    code: `import { defineFlow, EffectProfiles, LocalApp } from "telic";

const release = defineFlow("verified_release")
  .verifiedScope("scope.verify", {
    maxAttempts: 3,
    contextBind: "attempt_ctx",
    body: (s) => s
      .call("step.propose", "agent.propose", { kind: "binding", name: "attempt_ctx" }, "proposal")
      .effect("step.publish", "release.publish", EffectProfiles.onCommit(),
              { kind: "binding", name: "proposal" }, "primary")
      .result({ kind: "binding", name: "proposal" }),
    criterion: (c) => c
      .call("step.check", "verifier.check", { kind: "input" }, "verdict")
      .result({ kind: "binding", name: "verdict" }),
    bind: "verified",
  })
  .finishBinding("verified");

const result = await app.run(release, {}); // Evolvable PlanId · 0 leaked mutations`,
  },
  {
    id: 'python',
    label: 'Python',
    file: 'release.py',
    origin: 'sdk/python · Layer 3',
    outcome: 'Attempt 1 rejected (0 mutations) -> Attempt 2 verified & published',
    code: `from telic import EffectProfiles, LocalApp, define_flow

release = (
    define_flow("verified_release")
    .verified_scope(
        "scope.verify",
        max_attempts=3,
        context_bind="attempt_ctx",
        body=lambda s: (
            s.call("step.propose", "agent.propose", {"kind": "binding", "name": "attempt_ctx"}, "proposal")
            .effect("step.publish", "release.publish", EffectProfiles.on_commit(),
                    {"kind": "binding", "name": "proposal"}, "primary")
            .result({"kind": "binding", "name": "proposal"})
        ),
        criterion=lambda c: c.call("step.check", "verifier.check", {"kind": "input"}, "verdict")
                             .result({"kind": "binding", "name": "verdict"}),
        bind="verified",
    )
    .finish_binding("verified")
)

result = app.run(release, {})`,
  },
  {
    id: 'rust',
    label: 'Rust',
    file: 'release.rs',
    origin: 'crates/telic-sdk · Layer 3',
    outcome: 'Attempt 1 rejected (0 mutations) -> Attempt 2 verified & published',
    code: `use telic::{Expression, LocalApp, SimpleFlow, effect_on_commit};

let mut flow = SimpleFlow::<EmptyInput, Proposal>::new("verified_release");
let verified = flow.verified_scope::<Proposal, _, _>(
    "scope.verify", Some(3), Some("attempt_ctx".into()), false,
    |s| s
        .call("step.propose", "agent.propose", Expression::Binding { name: "attempt_ctx".into() }, "proposal")
        .effect("step.publish", "release.publish", effect_on_commit(),
                Expression::Binding { name: "proposal".into() }, "primary")
        .result(Expression::Binding { name: "proposal".into() }),
    |c| c.call("step.check", "verifier.check", Expression::Input, "verdict")
         .result(Expression::Binding { name: "verdict".into() }),
    "verified",
);
let candidate = flow.finish_binding(&verified);
let result = app.run(&candidate, &EmptyInput {}, "run:verified-release")?;`,
  },
  {
    id: 'go',
    label: 'Go',
    file: 'release.go',
    origin: 'sdk/go · Layer 3',
    outcome: 'Attempt 1 rejected (0 mutations) -> Attempt 2 verified & published',
    code: `flow, _ := telic.NewSimpleFlow[map[string]string, Proposal]("verified_release")
verified := telic.SimpleVerifiedScope[map[string]string, Proposal, Proposal](
    flow, "scope.verify", 3, "attempt_ctx", false,
    func(s *telic.SimpleRegionBuilder) telic.Region {
        return s.
            Call("step.propose", "agent.propose", telic.BindingExpr("attempt_ctx"), "proposal").
            Effect("step.publish", "release.publish", telic.EffectProfileOnCommit(),
                   telic.BindingExpr("proposal"), "primary").
            Result(telic.BindingExpr("proposal"))
    },
    func(c *telic.SimpleRegionBuilder) telic.Region {
        return c.Call("step.check", "verifier.check", telic.InputExpr(), "verdict").
            Result(telic.BindingExpr("verdict"))
    },
    "verified",
)
result, err := telic.RunLocal(app, flow.FinishBinding(verified), map[string]string{}, "run:release")`,
  },
  {
    id: 'yaml',
    label: 'telic.yaml',
    file: 'telic.yaml',
    origin: 'telic apply · sugared manifest',
    outcome: 'Calibrated oracle · Converged in 2 attempts · 0 leaked mutations',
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
  /(\.(?:verifiedScope|verified_scope|call|effect|result|finishBinding|finish_binding|run|SimpleVerifiedScope|Call|Effect|Result|FinishBinding|RunLocal)(?=\())/;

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
      <div className="overflow-x-auto px-4 py-4 text-left font-mono text-[12px] leading-[21px] text-text-sub-600 sm:px-6 sm:py-6 sm:text-[12.5px] sm:leading-[22px] lg:h-[420px]">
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
            Verified execution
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
