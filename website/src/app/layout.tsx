import './globals.css';
import { RootProvider } from 'fumadocs-ui/provider';
import localFont from 'next/font/local';
import type { Metadata } from 'next';
import type { ReactNode } from 'react';
// Fonts are served from npm packages, so the build fetches nothing from a font host.
import '@fontsource-variable/inter/wght.css';
import '@fontsource-variable/jetbrains-mono/wght.css';
// Free stand-in for the licensed display face the token stack names first.
import '@fontsource/instrument-serif/400.css';

// The packaged JetBrains Mono subsets omit arrows and box drawing, so text diagrams would fall
// back to a proportional face and lose their columns. This file carries only those ranges from the
// official JetBrains Mono 2.304 variable font (OFL, see src/fonts/JetBrainsMono-OFL.txt).
const jetbrainsMonoDiagram = localFont({
  src: '../fonts/JetBrainsMono-Diagram.woff2',
  weight: '100 800',
  variable: '--font-jetbrains-mono-diagram',
  display: 'swap',
  adjustFontFallback: false,
  declarations: [{ prop: 'unicode-range', value: 'U+2190-21FF, U+2500-25FF' }],
});

export const metadata: Metadata = {
  title: {
    default: 'Telic · Programs that stay correct across crashes, retries and upgrades',
    template: '%s · Telic',
  },
  description:
    'Telic is a semantic execution fabric for programs that must remain correct across suspension, retries, external side effects, worker changes, replay and live evolution. Unreleased source candidate; build from source.',
};

export default function Layout({ children }: { children: ReactNode }) {
  return (
    <html
      lang="en"
      className={jetbrainsMonoDiagram.variable}
      suppressHydrationWarning
    >
      <body className="flex min-h-screen flex-col font-sans antialiased">
        <RootProvider search={{ options: { type: 'static' } }}>{children}</RootProvider>
      </body>
    </html>
  );
}
