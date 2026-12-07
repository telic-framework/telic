import { repo, site } from '@/.source';
import { loader } from 'fumadocs-core/source';
import type { PageTree } from 'fumadocs-core/server';
import { docEntryMeta, docPillars, docUrl, repoDocs, type DocEntry, type DocPillar } from './docs-map';

type SourceFile = { type: string; path: string; data: Record<string, unknown> };

function filesOf(collection: { toFumadocsSource(): { files: unknown } }): SourceFile[] {
  const raw = collection.toFumadocsSource().files;
  return (typeof raw === 'function' ? (raw as () => unknown[])() : raw) as SourceFile[];
}

const siteSource = site.toFumadocsSource();

// Repository pages take their URL, title and description from docs-map.ts.
const repoFiles = filesOf(repo).flatMap((file) => {
  if (file.type !== 'page') return [];
  const entry = repoDocs.get(file.path);
  if (!entry) return [];
  return [
    {
      ...file,
      path: `${entry.slug}.md`,
      data: { ...file.data, title: entry.title, description: entry.description },
    },
  ];
});

export const source = loader({
  baseUrl: '/docs',
  source: { files: [...filesOf(site), ...repoFiles] } as unknown as typeof siteSource,
});

/**
 * Three-pillar sidebar tree with `root: true` folders so Fumadocs renders
 * clean top tabs (`tabMode="top"`) while preserving every existing /docs URL.
 */
export const pageTree: PageTree.Root = {
  name: 'Telic',
  children: docPillars.map((pillar) => ({
    type: 'folder' as const,
    name: pillar.title,
    description: pillar.description,
    root: true,
    children: pillar.groups.flatMap((group) => [
      { type: 'separator' as const, name: group.title },
      ...group.pages.map((page) => ({
        type: 'page' as const,
        name: page.title,
        url: docUrl(page.slug),
      })),
    ]),
  })),
};

export function entryMetaOf(
  slugs: string[] | undefined
): { entry: DocEntry; pillar: DocPillar } | undefined {
  const slug = (slugs ?? []).join('/');
  const meta = docEntryMeta.get(slug);
  return meta ? { entry: meta.entry, pillar: meta.pillar } : undefined;
}
