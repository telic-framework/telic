'use client';

import type { LayoutLoaderDefinition, MermaidConfig } from 'mermaid';
import { useTheme } from 'next-themes';
import { useEffect, useId, useLayoutEffect, useRef, useState } from 'react';

/*
 * Rendering follows the Codex desktop app's Mermaid pipeline: ELK layered
 * layout behind a flowchart wrapper that pads rectangle nodes and turns
 * decisions into dashed rectangles, SVG labels, pill edge labels, open
 * chevron arrowheads, and one themeCSS block over a monochrome palette.
 */

type Palette = {
  node: string;
  nodeBorder: string;
  decision: string;
  text: string;
  labelText: string;
  line: string;
  label: string;
  labelBorder: string;
  cluster: string;
  clusterBorder: string;
};

/** Monochrome ink on the Offloop tokens (hue 258 tint); no accent hue. */
const palettes: Record<'light' | 'dark', Palette> = {
  light: {
    node: '#ffffff',
    nodeBorder: 'rgba(14, 33, 62, 0.12)',
    decision: '#f9f9f9',
    text: '#1a1a1a',
    labelText: '#4d4d4d',
    line: '#8b909b',
    label: '#ffffff',
    labelBorder: 'rgba(14, 33, 62, 0.12)',
    cluster: 'rgba(14, 33, 62, 0.03)',
    clusterBorder: 'rgba(14, 33, 62, 0.10)',
  },
  dark: {
    node: '#2b2c30',
    nodeBorder: 'rgba(255, 255, 255, 0.10)',
    decision: '#232427',
    text: '#f3f3f3',
    labelText: '#c9cbd0',
    line: '#80858f',
    label: '#1d1e21',
    labelBorder: 'rgba(255, 255, 255, 0.12)',
    cluster: 'rgba(255, 255, 255, 0.03)',
    clusterBorder: 'rgba(255, 255, 255, 0.10)',
  },
};

const LAYOUT = 'telic-flowchart';

function themeCss(p: Palette) {
  return `
.node text { font-size: 14px; font-weight: 600; letter-spacing: normal; fill: ${p.text}; }
.edgeLabels text { font-size: 13px; font-weight: 600; letter-spacing: -0.08px; fill: ${p.labelText}; }
.node tspan[font-weight="normal"], .edgeLabels tspan[font-weight="normal"] { font-weight: 600; }
.edgeLabel .label rect, .edgeLabel rect.background {
  opacity: 1; rx: 13px; ry: 13px; fill: ${p.label}; stroke: ${p.labelBorder}; stroke-width: 1px;
}
.node rect, .node circle, .node ellipse, .node polygon, .node path {
  fill: ${p.node}; stroke: ${p.nodeBorder}; stroke-width: 1px;
}
.node rect { rx: 16px; ry: 16px; }
.node, .node rect, .node path, .node polygon, .edgeLabel { filter: none !important; }
.mermaid-decision .label-container { fill: ${p.decision}; stroke: ${p.line}; stroke-dasharray: 2 2; }
.cluster rect { fill: ${p.cluster}; stroke: ${p.clusterBorder}; rx: 16px; ry: 16px; }
.edgePaths .flowchart-link { stroke: ${p.line}; stroke-width: 1px; stroke-linecap: round; stroke-linejoin: round; }
.marker { fill: ${p.line}; stroke: ${p.line}; }
`;
}

function config(p: Palette, dark: boolean, fontFamily: string): MermaidConfig {
  return {
    startOnLoad: false,
    securityLevel: 'strict',
    suppressErrorRendering: true,
    theme: 'base',
    darkMode: dark,
    fontFamily,
    htmlLabels: false,
    layout: LAYOUT,
    themeCSS: themeCss(p),
    themeVariables: {
      fontFamily,
      fontSize: '14px',
      background: 'transparent',
      primaryColor: p.node,
      primaryTextColor: p.text,
      primaryBorderColor: p.nodeBorder,
      secondaryColor: p.decision,
      tertiaryColor: p.decision,
      textColor: p.text,
      lineColor: p.line,
      mainBkg: p.node,
      nodeBorder: p.nodeBorder,
      nodeTextColor: p.text,
      clusterBkg: p.cluster,
      clusterBorder: p.clusterBorder,
      edgeLabelBackground: p.label,
    },
    flowchart: { useMaxWidth: false, wrappingWidth: 260 },
    sequence: { useMaxWidth: false },
    state: { useMaxWidth: false },
    class: { useMaxWidth: false },
    er: { useMaxWidth: false },
  };
}

type MermaidApi = (typeof import('mermaid'))['default'];
let mermaidPromise: Promise<MermaidApi> | undefined;

/** Non-breaking spaces survive SVG whitespace collapsing, unlike padding. */
const LABEL_INSET = '\u00a0\u00a0';

const RECT_SHAPES = ['rect', 'squareRect', 'proc', 'process', 'rectangle', 'rounded', 'roundedRect', 'event'];
const DECISION_SHAPES = ['diamond', 'diam', 'decision', 'question'];

/** Load Mermaid once and register ELK plus the flowchart wrapper. */
function loadMermaid() {
  mermaidPromise ??= (async () => {
    const [{ default: mermaid }, { default: elkLayouts }] = await Promise.all([
      import('mermaid'),
      import('@mermaid-js/layout-elk'),
    ]);
    const layered = elkLayouts.find((layout) => layout.name === 'elk') as LayoutLoaderDefinition;
    const flowchart: LayoutLoaderDefinition = {
      ...layered,
      name: LAYOUT,
      loader: async () => {
        const elk = await layered.loader();
        return {
          async render(data, svg, helpers, options) {
            for (const node of data.nodes) {
              if (node.isGroup) continue;
              if (DECISION_SHAPES.includes(node.shape ?? '')) {
                node.shape = 'rect';
                node.cssClasses = `${node.cssClasses ?? ''} mermaid-decision`;
              }
              if (RECT_SHAPES.includes(node.shape ?? '')) {
                node.shape = 'rect';
                node.padding = 16;
                (node as { labelPaddingX?: number }).labelPaddingX = 36;
                node.height = Math.max(node.height ?? 0, 60);
              }
            }
            // Reserve room for the pill padding before ELK measures edge labels,
            // so a padded label never overlaps the node it sits beside.
            for (const edge of data.edges) {
              if (typeof edge.label === 'string' && edge.label.trim())
                edge.label = `${LABEL_INSET}${edge.label}${LABEL_INSET}`;
            }
            await elk.render(data, svg, helpers, options);
          },
        };
      },
    };
    mermaid.registerLayoutLoaders([...elkLayouts, flowchart]);
    return mermaid;
  })();
  return mermaidPromise;
}

/** Open chevron arrowheads whose tip lands exactly on the path end. */
function reshapeMarkers(svg: SVGSVGElement) {
  const half = 4.5 / Math.SQRT2;
  const back = 4 - half;
  for (const marker of svg.querySelectorAll<SVGMarkerElement>(
    'marker[id*="-pointEnd"], marker[id*="-pointStart"]',
  )) {
    const end = marker.id.includes('-pointEnd');
    marker.setAttribute('viewBox', '-5 -5 10 10');
    marker.setAttribute('markerWidth', '10');
    marker.setAttribute('markerHeight', '10');
    marker.setAttribute('refX', end ? '4' : '-4');
    marker.setAttribute('refY', '0');
    // Some start markers are polygons; every point marker becomes the same chevron path.
    const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
    path.setAttribute('class', 'arrowMarkerPath');
    path.setAttribute(
      'd',
      end
        ? `M 0 0 L 4 0 M ${back} ${-half} L 4 0 L ${back} ${half}`
        : `M 0 0 L -4 0 M ${-back} ${-half} L -4 0 L ${-back} ${half}`,
    );
    Object.assign(path.style, {
      fill: 'none',
      strokeWidth: '1',
      strokeDasharray: 'none',
      strokeLinecap: 'round',
      strokeLinejoin: 'round',
    });
    marker.replaceChildren(path);
  }
}

/** Pad each edge label background into a 26px-tall pill around its text. */
function padEdgeLabels(svg: SVGSVGElement) {
  for (const label of svg.querySelectorAll<SVGGElement>('.edgeLabel')) {
    const rect = label.querySelector<SVGRectElement>('rect.background, .label rect');
    const text = label.querySelector<SVGTextElement>('text');
    if (!rect || !text || !text.textContent?.trim()) continue;
    const box = text.getBBox();
    const height = Math.max(26, box.height + 8);
    // The label text already carries LABEL_INSET on each side.
    rect.setAttribute('x', String(box.x - 4));
    rect.setAttribute('y', String(box.y - (height - box.height) / 2));
    rect.setAttribute('width', String(box.width + 8));
    rect.setAttribute('height', String(height));
  }
}

function finish(svg: SVGSVGElement | null | undefined, fit: boolean) {
  if (!svg) return;
  reshapeMarkers(svg);
  padEdgeLabels(svg);
  if (fit) {
    svg.removeAttribute('height');
    svg.style.maxWidth = '100%';
    svg.style.height = 'auto';
  }
}

export function Mermaid({ chart }: { chart: string }) {
  const id = useId().replace(/[^a-zA-Z0-9_-]/g, '');
  const { resolvedTheme } = useTheme();
  const host = useRef<HTMLDivElement>(null);
  const expanded = useRef<HTMLDivElement>(null);
  const dialog = useRef<HTMLDialogElement>(null);
  const [rendered, setRendered] = useState<{ svg: string; width: number }>();
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let cancelled = false;
    const theme = resolvedTheme === 'dark' ? 'dark' : 'light';
    void (async () => {
      try {
        const mermaid = await loadMermaid();
        await document.fonts.ready;
        const fontFamily = getComputedStyle(document.body).fontFamily;
        mermaid.initialize(config(palettes[theme], theme === 'dark', fontFamily));
        const { svg } = await mermaid.render(`mermaid-${id}-${theme}`, chart);
        const viewBox = /viewBox="[\d.-]+ [\d.-]+ ([\d.]+)/.exec(svg);
        if (!cancelled) {
          setRendered({ svg, width: Number(viewBox?.[1] ?? 0) });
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

  // Post-process the live SVG: text measurement needs it visible on the page.
  useLayoutEffect(() => {
    finish(host.current?.querySelector('svg'), true);
  }, [rendered]);

  if (failed || !rendered) {
    // Keep the source readable while the diagram loads or if it cannot render.
    return (
      <pre className="not-prose my-6 overflow-x-auto rounded-2xl bg-fd-muted p-4 text-sm">
        <code>{chart}</code>
      </pre>
    );
  }

  return (
    <figure className="not-prose group/mermaid relative my-6 rounded-2xl bg-fd-muted">
      <div className="overflow-x-auto">
        <div
          ref={host}
          className="mx-auto flex min-h-60 items-center justify-center p-6 [&>svg]:block"
          // Wide diagrams fit the column but never shrink past a legible scale; then they scroll.
          style={{ minWidth: Math.min(rendered.width + 48, 960) }}
          // Mermaid output rendered with securityLevel "strict" from repository Markdown.
          dangerouslySetInnerHTML={{ __html: rendered.svg }}
        />
      </div>
      <button
        type="button"
        onClick={() => {
          dialog.current?.showModal();
          finish(expanded.current?.querySelector('svg'), false);
        }}
        className="absolute right-3 top-3 cursor-pointer rounded-full bg-fd-background px-3 py-1 text-label-xs text-text-soft-500 opacity-0 shadow-regular-xs transition-opacity hover:text-text-strong-950 focus-visible:opacity-100 group-hover/mermaid:opacity-100"
      >
        Expand
      </button>
      <dialog
        ref={dialog}
        aria-label="Diagram"
        onClick={(event) => {
          if (event.target === event.currentTarget) dialog.current?.close();
        }}
        className="m-auto max-h-[90vh] max-w-[95vw] overflow-auto rounded-3xl bg-fd-muted p-8 backdrop:bg-black/40"
      >
        <div
          ref={expanded}
          className="[&>svg]:block [&>svg]:max-w-none"
          style={{ width: rendered.width }}
          dangerouslySetInnerHTML={{ __html: rendered.svg }}
        />
      </dialog>
    </figure>
  );
}
