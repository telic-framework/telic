'use client';

import { useTheme } from 'next-themes';
import { useEffect, useId, useState } from 'react';

/** Monochrome ink palettes that follow the Offloop tokens; no accent hue. */
const palettes = {
  light: {
    background: '#ffffff',
    primaryColor: '#ffffff',
    primaryTextColor: '#1a1a1a',
    primaryBorderColor: '#c9ccd3',
    secondaryColor: '#f6f7f9',
    tertiaryColor: '#ffffff',
    lineColor: '#6b7180',
    textColor: '#1a1a1a',
    // Matches the figure surface (--sem-bg-weak-50) so labels sit on the page.
    edgeLabelBackground: '#f9f9f9',
    clusterBkg: '#f9f9f9',
    clusterBorder: '#d9dce2',
  },
  dark: {
    background: '#161719',
    primaryColor: '#2c2d31',
    primaryTextColor: '#f5f5f5',
    primaryBorderColor: '#45474d',
    secondaryColor: '#232427',
    tertiaryColor: '#161719',
    lineColor: '#9a9ea8',
    textColor: '#f5f5f5',
    edgeLabelBackground: '#212225',
    clusterBkg: '#1d1e21',
    clusterBorder: '#3a3c41',
  },
} as const;

/** Wide diagrams scale down to this width at most, then scroll, so labels stay legible. */
const MIN_READABLE_WIDTH = 1100;

/** Renders a ```mermaid code block from repository Markdown as a diagram. */
export function Mermaid({ chart }: { chart: string }) {
  const id = useId().replace(/[^a-zA-Z0-9_-]/g, '');
  const { resolvedTheme } = useTheme();
  const [svg, setSvg] = useState<string>();
  const [naturalWidth, setNaturalWidth] = useState<number>();
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let cancelled = false;
    const theme = resolvedTheme === 'dark' ? 'dark' : 'light';
    void (async () => {
      try {
        const { default: mermaid } = await import('mermaid');
        mermaid.initialize({
          startOnLoad: false,
          securityLevel: 'strict',
          theme: 'base',
          fontFamily: 'var(--font-sans), Inter, system-ui, sans-serif',
          themeVariables: { ...palettes[theme], fontSize: '14px' },
        });
        const result = await mermaid.render(`mermaid-${id}-${theme}`, chart);
        if (!cancelled) {
          const viewBox = /viewBox="[\d.-]+ [\d.-]+ ([\d.]+)/.exec(result.svg);
          setNaturalWidth(viewBox ? Number(viewBox[1]) : undefined);
          setSvg(result.svg);
          setFailed(false);
        }
      } catch {
        if (!cancelled) setFailed(true);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [chart, id, resolvedTheme]);

  if (failed || !svg) {
    // Keep the source readable while the diagram loads or if it cannot render.
    return (
      <pre className="not-prose my-6 overflow-x-auto rounded-2xl bg-fd-muted p-4 text-sm">
        <code>{chart}</code>
      </pre>
    );
  }

  return (
    <figure className="not-prose my-6 overflow-x-auto rounded-2xl bg-fd-muted p-6">
      <div
        className="mx-auto [&>svg]:mx-auto [&>svg]:block [&>svg]:h-auto [&>svg]:w-full"
        style={{
          minWidth: naturalWidth ? Math.min(naturalWidth, MIN_READABLE_WIDTH) : undefined,
          maxWidth: naturalWidth,
        }}
        // Mermaid output rendered with securityLevel "strict" from repository Markdown.
        dangerouslySetInnerHTML={{ __html: svg }}
      />
    </figure>
  );
}
