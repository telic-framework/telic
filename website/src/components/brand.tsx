export { GITHUB_URL } from '@/lib/docs-map';

/**
 * The Telic mark: a path that bends once and arrives at its end. Telos is the
 * end a thing is for; the dot is the Result, the open ring the Run around it.
 * Drawn in the current ink, with no tile.
 */
export function TelicMark({ className }: { className?: string }) {
  return (
    <svg viewBox="0 0 20 20" fill="none" aria-hidden="true" className={className}>
      <path
        d="M16.2 6.1A7.2 7.2 0 1 0 17.2 10"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinecap="round"
      />
      <path d="M2.8 10H10" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" />
      <circle cx="10" cy="10" r="2.7" fill="currentColor" />
    </svg>
  );
}

/** Mark plus wordmark. The wordmark is set in the display serif. */
export function TelicLogo() {
  return (
    <span className="inline-flex items-center gap-2 text-text-strong-950">
      <TelicMark className="size-5" />
      <span className="display-face-cjk font-[family-name:var(--font-display)] text-[22px] leading-none tracking-[-0.01em]">
        Telic
      </span>
    </span>
  );
}

export function GitHubIcon({ className }: { className?: string }) {
  return (
    <svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true" className={className}>
      <path d="M8 .2a8 8 0 0 0-2.53 15.59c.4.07.55-.17.55-.38v-1.34c-2.23.48-2.7-1.07-2.7-1.07-.36-.93-.89-1.17-.89-1.17-.73-.5.05-.49.05-.49.8.06 1.23.83 1.23.83.71 1.22 1.87.87 2.33.66.07-.52.28-.87.5-1.07-1.77-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82a7.6 7.6 0 0 1 4 0c1.53-1.03 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.28.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48v2.19c0 .21.15.46.55.38A8 8 0 0 0 8 .2Z" />
    </svg>
  );
}
