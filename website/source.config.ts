import path from 'node:path';
import { defineConfig, defineDocs, frontmatterSchema } from 'fumadocs-mdx/config';
import { z } from 'zod';
import { GITHUB_BLOB_URL, docUrl, repoDocs } from './src/lib/docs-map';

const repoRoot = path.resolve(process.cwd(), '..');

/** Pages written for the site itself. */
export const site = defineDocs({ dir: 'content/docs' });

/**
 * Pages compiled from the repository's own Markdown. The list is the curated
 * set in src/lib/docs-map.ts; nothing is copied into the website.
 */
export const repo = defineDocs({
  dir: '..',
  docs: {
    files: [...repoDocs.keys()],
    // Repository Markdown has no frontmatter; titles come from docs-map.ts.
    schema: frontmatterSchema.extend({ title: z.string().default('') }),
  },
  meta: { files: [] },
});

type Node = {
  type: string;
  url?: string;
  depth?: number;
  lang?: string | null;
  value?: string;
  name?: string;
  attributes?: { type: string; name: string; value: string }[];
  children?: Node[];
};

function walk(node: Node, visit: (node: Node) => void) {
  visit(node);
  for (const child of node.children ?? []) walk(child, visit);
}

/**
 * For repository Markdown only: drop the leading `# Title` (the page renders
 * its own) and turn relative links into site routes when the target is
 * published here, or into GitHub links when it is not.
 */
function remarkRepositoryDoc() {
  return (tree: Node, file: { path?: string }) => {
    if (!file.path) return;
    const source = path.relative(repoRoot, file.path).split(path.sep).join('/');
    if (!repoDocs.has(source)) return;

    const children = tree.children ?? [];
    const title = children.findIndex((node) => node.type === 'heading' && node.depth === 1);
    if (title !== -1) children.splice(title, 1);

    walk(tree, (node) => {
      if ((node.type !== 'link' && node.type !== 'image') || !node.url) return;
      if (/^([a-z][a-z0-9+.-]*:|\/\/|#|\/)/i.test(node.url)) return;
      const [target, hash] = node.url.split('#');
      const resolved = path.posix.normalize(path.posix.join(path.posix.dirname(source), target));
      const entry = repoDocs.get(resolved);
      const suffix = hash ? `#${hash}` : '';
      node.url = entry ? `${docUrl(entry.slug)}${suffix}` : `${GITHUB_BLOB_URL}/${resolved}${suffix}`;
    });
  };
}

/** Turn ```mermaid code blocks into the client-rendered <Mermaid> diagram. */
function remarkMermaid() {
  return (tree: Node) => {
    walk(tree, (node) => {
      if (node.type !== 'code' || node.lang !== 'mermaid') return;
      const chart = node.value ?? '';
      node.type = 'mdxJsxFlowElement';
      node.name = 'Mermaid';
      node.attributes = [{ type: 'mdxJsxAttribute', name: 'chart', value: chart }];
      node.children = [];
      delete node.lang;
      delete node.value;
    });
  };
}

export default defineConfig({
  mdxOptions: {
    remarkPlugins: (plugins) => [remarkRepositoryDoc, remarkMermaid, ...plugins],
  },
});
