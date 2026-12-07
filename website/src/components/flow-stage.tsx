'use client';

import { motion } from 'motion/react';
import { useState } from 'react';
import { WindowShell } from '@/offloop/browser-shell';
import { Button } from '@/offloop/button';
import { uiMotionSpring } from '@/offloop/motion';

/**
 * The Plan ID every sample below seals to. Measured, not illustrative: each of
 * the four snippets was run against the Rust engine built from this checkout
 * (`cargo build -p telic-cli`) and printed this value. Re-run them if the
 * frozen IR or the sample changes.
 */
export const HELLO_PLAN_ID =
  'sha256:2b5a9396842f0bc7f06ddebaaa780385ff8d7ccee3fd7e2b48be3ae98fde035e';

export const flowTabs: {
  id: string;
  label: string;
  file: string;
  origin: string;
  code: string;
}[] = [
  {
    id: 'typescript',
    label: 'TypeScript',
    file: 'flow.mjs',
    origin: 'sdk/typescript',
    code: `import { CliEngine, FlowBuilder } from "./sdk/typescript/dist/src/index.js";

const candidate = new FlowBuilder("hello", {}, {})
  .component("example.echo", {}, {}, "telic.component-output/1", {
    capability: "echo",
  })
  .call("call.echo", "example.echo", { kind: "input" }, "message")
  .finish({ kind: "binding", name: "message" });

const plan = await new CliEngine("./target/debug/telic").seal(candidate);
console.log(plan.plan_id);`,
  },
  {
    id: 'python',
    label: 'Python',
    file: 'flow.py',
    origin: 'sdk/python',
    code: `from telic import CliEngine, FlowBuilder

candidate = (
    FlowBuilder("hello", {}, {})
    .component(
        "example.echo", {}, {}, "telic.component-output/1",
        {"capability": "echo"},
    )
    .call("call.echo", "example.echo", {"kind": "input"}, "message")
    .finish({"kind": "binding", "name": "message"})
)

plan = CliEngine("./target/debug/telic").seal(candidate)
print(plan["plan_id"])`,
  },
  {
    id: 'rust',
    label: 'Rust',
    file: 'flow.rs',
    origin: 'crates/telic-sdk',
    code: `use std::collections::BTreeMap;
use serde_json::json;
use telic::{CliEngine, Engine, Expression, FlowBuilder, COMPONENT_OUTPUT_ARTIFACT_KIND};

let candidate = FlowBuilder::new("hello", json!({}), json!({}))
    .component(
        "example.echo", json!({}), json!({}), COMPONENT_OUTPUT_ARTIFACT_KIND,
        BTreeMap::from([("capability".to_owned(), "echo".to_owned())]),
    )
    .call("call.echo", "example.echo", Expression::Input, "message")
    .finish(Expression::Binding { name: "message".to_owned() });

let plan = CliEngine::new("./target/debug/telic").seal(&candidate)?;
println!("{}", plan.plan_id);`,
  },
  {
    id: 'go',
    label: 'Go',
    file: 'flow.go',
    origin: 'sdk/go',
    code: `engine := telic.CliEngine{Executable: "./target/debug/telic"}

candidate := telic.NewFlow("hello", telic.EmptyObjectSchema(), telic.EmptyObjectSchema()).
    Component(
        "example.echo", telic.EmptyObjectSchema(), telic.EmptyObjectSchema(),
        telic.ComponentOutputArtifactKind, map[string]string{"capability": "echo"},
    ).
    Call("call.echo", "example.echo", telic.InputExpr(), "message").
    Finish(telic.BindingExpr("message"))

plan, err := engine.Seal(candidate)
fmt.Println(plan.PlanID, err)`,
  },
];

// The builder verbs every SDK shares; set in the strong ink so the four
// languages read as one program.
const VERB = /(\.(?:component|call|finish|seal|Component|Call|Finish|Seal)(?=\())/;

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

/** One frame of the stage: an editor window with one language's Flow and the Plan it seals to. */
export function FlowFrame({ index, animate }: { index: number; animate: boolean }) {
  const active = flowTabs[index] ?? flowTabs[0];

  return (
    <WindowShell title={active.file} detail={` — ${active.origin}`}>
      <div className="overflow-x-auto px-4 py-4 text-left font-mono text-[12px] leading-[21px] text-text-sub-600 sm:px-6 sm:py-6 sm:text-[12.5px] sm:leading-[22px] lg:h-[372px]">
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
            Plan ID, identical from all four SDKs
          </dt>
          <dd className="no-scrollbar mt-1 overflow-x-auto whitespace-nowrap font-mono text-[12px] text-text-strong-950 sm:text-[12.5px]">
            {HELLO_PLAN_ID}
          </dd>
        </div>
        <div className="px-4 py-3 text-left max-sm:hidden sm:px-6 sm:py-4">
          <dt className="text-paragraph-13 text-text-soft-500">Frozen IR</dt>
          <dd className="mt-1 font-mono text-[12.5px] text-text-strong-950">telic.ir/1</dd>
        </div>
        <div className="px-4 py-3 text-left max-sm:hidden sm:px-6 sm:py-4">
          <dt className="text-paragraph-13 text-text-soft-500">Sealed by</dt>
          <dd className="mt-1 text-label-sm text-text-strong-950">The Rust engine</dd>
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
