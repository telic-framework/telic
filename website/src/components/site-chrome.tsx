'use client';

import Link from 'next/link';
import { motion } from 'motion/react';
import type { ReactNode } from 'react';
import { cn } from '@/offloop/cn';
import { textFocusClassName } from '@/offloop/focus-feedback';
import { hoverLift, tapPress } from '@/offloop/site-motion';
import { DISPLAY_HEADING_CLASS, PAGE_INSET_X_CLASS, QUICK_SPRING } from '@/offloop/site-tokens';
import {
  HoverRoll,
  SiteButtonSheen,
  type SiteButtonVariant,
  siteButtonClass,
} from '@/offloop/site-ui';
import { useHydrationSafeReducedMotion } from '@/offloop/use-hydration-safe-reduced-motion';
import { GITHUB_URL, GitHubIcon, TelicLogo } from './brand';

const MotionLink = motion.create(Link);

/**
 * A router-link CTA built the way Offloop's site-ui prescribes for `<Link>`
 * hosts: `siteButtonClass` plus the shared `hoverLift` / `tapPress` springs,
 * with the sheen on the filled variant.
 */
export function SitePill({
  href,
  variant = 'primary',
  className,
  children,
}: {
  href: string;
  variant?: SiteButtonVariant;
  className?: string;
  children: ReactNode;
}) {
  const reduceMotion = useHydrationSafeReducedMotion();
  return (
    <MotionLink
      href={href}
      className={siteButtonClass(variant, className)}
      whileHover={hoverLift(reduceMotion)}
      whileTap={tapPress(reduceMotion)}
      transition={QUICK_SPRING}
    >
      {variant === 'primary' ? <SiteButtonSheen /> : null}
      <span className="relative z-10 inline-flex items-center gap-1.5">{children}</span>
    </MotionLink>
  );
}

/** A text link with the site's letter-roll hover. */
export function RollLink({
  href,
  label,
  className,
  external = false,
}: {
  href: string;
  label: string;
  className?: string;
  external?: boolean;
}) {
  const linkClass = cn(
    'group inline-flex text-label-13 text-text-soft-500 transition-colors duration-200 ease-entrance hover:text-text-strong-950',
    textFocusClassName,
    className
  );
  if (external) {
    return (
      <a href={href} target="_blank" rel="noreferrer" className={linkClass}>
        <HoverRoll text={label} />
      </a>
    );
  }
  return (
    <Link href={href} className={linkClass}>
      <HoverRoll text={label} />
    </Link>
  );
}

/** A whole-card link that lifts and presses on the shared springs. */
export function LiftLink({
  href,
  className,
  children,
}: {
  href: string;
  className?: string;
  children: ReactNode;
}) {
  const reduceMotion = useHydrationSafeReducedMotion();
  return (
    <MotionLink
      href={href}
      className={cn('group block outline-none', className)}
      whileHover={hoverLift(reduceMotion)}
      whileTap={tapPress(reduceMotion)}
      transition={QUICK_SPRING}
    >
      {children}
    </MotionLink>
  );
}

const navItems = [
  { label: 'Documentation', href: '/docs' },
  { label: 'Quick start', href: '/docs/quick-start' },
  { label: 'Verification & Plugins', href: '/docs/culmination-and-manifest' },
  { label: 'Specification', href: '/docs/specification' },
  { label: 'Status', href: '/docs/conformance' },
];

export function SiteHeader() {
  return (
    <header className="w-full">
      <div
        className={cn(
          'mx-auto flex h-16 max-w-[1280px] items-center justify-between gap-6',
          PAGE_INSET_X_CLASS
        )}
      >
        <Link href="/" className={cn('rounded-8', textFocusClassName)} aria-label="Telic">
          <TelicLogo />
        </Link>

        <div className="flex items-center gap-4 sm:gap-7">
          <nav className="hidden items-center gap-7 lg:flex" aria-label="Primary">
            {navItems.map((item) => (
              <RollLink key={item.href} href={item.href} label={item.label} />
            ))}
            <RollLink href={GITHUB_URL} label="GitHub" external />
          </nav>
          <RollLink href="/docs" label="Docs" className="lg:hidden" />
          <SitePill href="/docs/quick-start" className="py-[7px]">
            Build from source
          </SitePill>
        </div>
      </div>
    </header>
  );
}

const footerColumns = [
  {
    title: 'Documentation',
    links: [
      { label: 'Overview & Quick start', href: '/docs/quick-start' },
      { label: 'Durable execution', href: '/docs/durable-execution' },
      { label: 'Live evolution', href: '/docs/live-evolution' },
      { label: 'SDKs & integration', href: '/docs/sdks' },
      { label: 'Operations & troubleshooting', href: '/docs/troubleshooting' },
    ],
  },
  {
    title: 'Verification & Plugins',
    links: [
      { label: 'Culmination & telic.yaml', href: '/docs/culmination-and-manifest' },
      { label: 'Oracle & calibration', href: '/docs/oracle-and-calibration' },
      { label: 'Formal verification (Z3)', href: '/docs/formal-verification' },
      { label: 'Building plugins', href: '/docs/building-plugins' },
      { label: 'Official plugins', href: '/docs/plugins' },
    ],
  },
  {
    title: 'Specification & Reference',
    links: [
      { label: 'Semantic specification', href: '/docs/specification' },
      { label: 'CLI & manifest reference', href: '/docs/cli-and-manifest-reference' },
      { label: 'Version contracts', href: '/docs/version-contracts' },
      { label: 'Conformance & status', href: '/docs/conformance' },
      { label: 'Testing & verification', href: '/docs/testing' },
    ],
  },
];

export function SiteFooter() {
  return (
    <footer className={cn('mx-auto w-full max-w-[1280px] pb-12 pt-24 sm:pt-32', PAGE_INSET_X_CLASS)}>
      <div className="flex flex-col gap-x-12 gap-y-3 lg:flex-row lg:items-baseline">
        <p
          className={cn(
            DISPLAY_HEADING_CLASS,
            'text-marketing-wordmark max-sm:text-[40px] max-sm:leading-[48px]'
          )}
        >
          Telic
        </p>
        <p className="max-w-[460px] text-paragraph-13 text-text-soft-500">
          A semantic execution fabric. Unreleased source candidate: no release tag, no published
          package, no deployment.
        </p>
      </div>

      <div className="mt-14 grid grid-cols-2 gap-x-8 gap-y-10 sm:grid-cols-4">
        {footerColumns.map((column) => (
          <div key={column.title}>
            <p className="text-label-13 text-text-strong-950">{column.title}</p>
            <ul className="mt-4 flex flex-col gap-3">
              {column.links.map((link) => (
                <li key={link.href}>
                  <RollLink href={link.href} label={link.label} />
                </li>
              ))}
            </ul>
          </div>
        ))}
        <div>
          <p className="text-label-13 text-text-strong-950">Project</p>
          <ul className="mt-4 flex flex-col gap-3">
            <li>
              <a
                href={GITHUB_URL}
                target="_blank"
                rel="noreferrer"
                className={cn(
                  'group inline-flex items-center gap-1.5 text-label-13 text-text-soft-500 transition-colors duration-200 ease-entrance hover:text-text-strong-950',
                  textFocusClassName
                )}
              >
                <GitHubIcon className="size-3.5" />
                <HoverRoll text="GitHub" />
              </a>
            </li>
            <li className="text-paragraph-13 text-text-soft-500">Apache-2.0 or MIT</li>
          </ul>
        </div>
      </div>
    </footer>
  );
}
