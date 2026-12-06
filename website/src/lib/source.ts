import { repo, site } from '@/.source';
import { loader } from 'fumadocs-core/source';
import type { PageTree } from 'fumadocs-core/server';
import { docEntries, docGroups, docUrl, repoDocs } from './docs-map';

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

/** The sidebar, in the order docs-map.ts gives. */
export const pageTree: PageTree.Root = {
  name: 'Telic',
  children: docGroups.flatMap((group) => [
    { type: 'separator' as const, name: group.title },
    ...group.pages.map((page) => ({
      type: 'page' as const,
      name: page.title,
      url: docUrl(page.slug),
    })),
  ]),
};

export function repoPathOf(slugs: string[] | undefined): string | undefined {
  const slug = (slugs ?? []).join('/');
  return docEntries.find((entry) => entry.slug === slug)?.repo;
}
