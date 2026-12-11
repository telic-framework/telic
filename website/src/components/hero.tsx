'use client';

import Link from 'next/link';
import { useState } from 'react';
import { CapabilitySequence } from '@/offloop/capability-sequence';
import { cn } from '@/offloop/cn';
import { DISPLAY_HEADING_CLASS, PAGE_INSET_X_CLASS } from '@/offloop/site-tokens';
import { FlowFrame, flowTabs } from './flow-stage';
import { SitePill } from './site-chrome';

const STAGE_LABELS = flowTabs.map((tab) => tab.label);

/**
 * First screen: Evolvable × Bounded-Scale × Goal-Convergent headline + CTAs +
 * 5-tab runnable goal-convergent code stage (TypeScript, Python, Rust, Go, telic.yaml).
 */
export function Hero() {
  const [railSlot, setRailSlot] = useState<HTMLDivElement | null>(null);
  const riseClass = 'animate-nw-hero-rise motion-reduce:animate-none';

  return (
    <section className="mx-auto w-full max-w-[1440px]">
      <div
        className={cn(
          'mx-auto grid max-w-[1280px] grid-cols-1 items-start gap-y-5 pb-[46px] pt-[72px] sm:pt-[106px] lg:grid-cols-[minmax(0,1fr)_360px] lg:gap-x-12 lg:gap-y-8',
          PAGE_INSET_X_CLASS
        )}
      >
        <div className={cn('max-lg:mb-3 lg:col-start-1 lg:row-start-1', riseClass)}>
          <Link
            href="/docs/conformance#status-ladder"
            className="mb-5 inline-flex items-center gap-2 rounded-full border border-text-strong-950/10 bg-text-strong-950/[0.03] px-3 py-1 text-paragraph-xs text-text-soft-500 transition-colors hover:border-text-strong-950/20 hover:text-text-strong-950"
          >
            <span className="inline-block h-1.5 w-1.5 rounded-full bg-text-strong-950/60" />
            Pre-1.0 developer preview · Build from source
          </Link>
          <h1
            className={cn(
              DISPLAY_HEADING_CLASS,
              'max-w-[720px] text-balance text-marketing-display-section max-sm:text-[42px] max-sm:leading-[1.1] max-sm:tracking-[0px]'
            )}
          >
            Long-running computation that evolves, scales, and verifies itself.
          </h1>
        </div>
        <p
          className={cn(
            'max-w-[360px] text-paragraph-sm text-text-soft-400 lg:col-start-2 lg:row-start-1 lg:self-end lg:pb-1 lg:text-end',
            riseClass,
            '[animation-delay:80ms]'
          )}
        >
          Telic separates program meaning from concrete execution so live systems can upgrade
          without rewriting history, scale to 100k+ virtual workloads with bounded memory, and
          release changes only after independent verification converges.
        </p>
        <div
          className={cn(
            'flex flex-wrap items-center gap-x-3 gap-y-6 sm:gap-x-6 sm:gap-y-4 lg:col-span-2 lg:row-start-2',
            riseClass,
            '[animation-delay:160ms]'
          )}
        >
          <SitePill href="/docs/quick-start">Quick start</SitePill>
          <SitePill href="#three-pillars" variant="soft">
            See the 3 demos
          </SitePill>
          <div
            ref={setRailSlot}
            className="no-scrollbar -mx-3 flex h-9 min-w-0 flex-1 items-center overflow-x-auto max-sm:basis-full sm:mx-0 sm:justify-end"
          />
        </div>
      </div>

      <div className={cn('mx-auto max-w-[1280px] pb-10 sm:pb-16', PAGE_INSET_X_CLASS)}>
        <CapabilitySequence
          count={flowTabs.length}
          intervalMs={7000}
          labels={STAGE_LABELS}
          rail="tabs"
          railSlot={railSlot}
          manualReducedMotion
        >
          {(index, reduceMotion) => (
            <div className="rounded-28 bg-text-strong-950/[0.04] p-2 sm:p-8 lg:px-24 lg:py-16">
              <p className="px-2 pb-3 pt-2 text-paragraph-sm text-text-soft-500 sm:px-0 sm:pb-6 sm:pt-0">
                One verifiable, evolvable Flow in {flowTabs[index]?.label}. Every language compiles
                to the same content-addressed{' '}
                <code className="font-mono text-[0.92em] text-text-strong-950">telic.ir/1</code>{' '}
                Plan — ready for live upgrades, bounded virtual scheduling, and independent
                verification.
              </p>
              <FlowFrame index={index} animate={!reduceMotion} />
            </div>
          )}
        </CapabilitySequence>
      </div>
    </section>
  );
}
