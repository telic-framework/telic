'use client';

import { useState } from 'react';
import { CapabilitySequence } from '@/offloop/capability-sequence';
import { cn } from '@/offloop/cn';
import { DISPLAY_HEADING_CLASS, PAGE_INSET_X_CLASS } from '@/offloop/site-tokens';
import { FlowFrame, flowTabs } from './flow-stage';
import { SitePill } from './site-chrome';

const STAGE_LABELS = flowTabs.map((tab) => tab.label);

/**
 * The first screen, in the composition the ported hero uses: headline with the
 * page's actions under it on the left, the supporting line on the headline's
 * last line on the right, and the product stage under both. The stage's
 * language selector sits at the far end of the action row, outside the frame.
 */
export function Hero() {
  // The stage portals its tab rail here.
  const [railSlot, setRailSlot] = useState<HTMLDivElement | null>(null);
  const riseClass = 'animate-nw-hero-rise motion-reduce:animate-none';

  return (
    <section className="mx-auto w-full max-w-[1440px]">
      <div
        className={cn(
          'mx-auto grid max-w-[1280px] grid-cols-1 items-start gap-y-5 pb-[46px] pt-[72px] sm:pt-[106px] lg:grid-cols-[minmax(0,1fr)_331px] lg:gap-x-12 lg:gap-y-8',
          PAGE_INSET_X_CLASS
        )}
      >
        <div className={cn('max-lg:mb-3 lg:col-start-1 lg:row-start-1', riseClass)}>
          <h1
            className={cn(
              DISPLAY_HEADING_CLASS,
              'max-w-[680px] text-balance text-marketing-display-section max-sm:text-[44px] max-sm:leading-[1.1] max-sm:tracking-[0px]'
            )}
          >
            Programs that stay correct when everything around them changes.
          </h1>
        </div>
        <p
          className={cn(
            'max-w-[331px] text-paragraph-sm text-text-soft-400 lg:col-start-2 lg:row-start-1 lg:self-end lg:pb-1 lg:text-end',
            riseClass,
            '[animation-delay:80ms]'
          )}
        >
          Telic is a semantic execution fabric for work that outlives a process: it survives
          crashes, retries, lost responses, worker changes and live upgrades without redoing or
          reinterpreting what already happened.
        </p>
        <div
          className={cn(
            'flex flex-wrap items-center gap-x-3 gap-y-6 sm:gap-x-6 sm:gap-y-4 lg:col-span-2 lg:row-start-2',
            riseClass,
            '[animation-delay:160ms]'
          )}
        >
          <SitePill href="/docs/quick-start">Build from source</SitePill>
          <SitePill href="/docs" variant="soft">
            Read the docs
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
          intervalMs={6000}
          labels={STAGE_LABELS}
          rail="tabs"
          railSlot={railSlot}
          manualReducedMotion
        >
          {(index, reduceMotion) => (
            <div className="rounded-28 bg-text-strong-950/[0.04] p-2 sm:p-8 lg:px-24 lg:py-16">
              <p className="px-2 pb-3 pt-2 text-paragraph-sm text-text-soft-500 sm:px-0 sm:pb-6 sm:pt-0">
                One Flow, written in {flowTabs[index]?.label}. Every SDK hands the same candidate to
                the Rust engine, which seals it into one content-addressed Plan.
              </p>
              <FlowFrame index={index} animate={!reduceMotion} />
            </div>
          )}
        </CapabilitySequence>
      </div>
    </section>
  );
}
