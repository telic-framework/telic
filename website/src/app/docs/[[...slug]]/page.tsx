import { DocsBody, DocsDescription, DocsPage, DocsTitle } from 'fumadocs-ui/page';
import { notFound } from 'next/navigation';
import { getMDXComponents } from '@/../mdx-components';
import { DOC_STATUS_LABELS, GITHUB_BLOB_URL } from '@/lib/docs-map';
import { entryMetaOf, source } from '@/lib/source';
import { articleTypography } from '@/offloop/article-typography';

export default async function Page(props: { params: Promise<{ slug?: string[] }> }) {
  const params = await props.params;
  const page = source.getPage(params.slug);
  if (!page) notFound();

  const MDX = page.data.body;
  const meta = entryMetaOf(params.slug);
  const repoPath = meta?.entry.repo;
  const statusLabel = meta ? DOC_STATUS_LABELS[meta.entry.status] : undefined;

  return (
    <DocsPage
      toc={page.data.toc}
      full={page.data.full}
      container={{ className: 'min-w-0 max-w-full' }}
      article={{ className: 'min-w-0 max-w-full' }}
    >
      {meta ? (
        <div className="mb-1 flex flex-wrap items-center gap-2 text-paragraph-13 text-text-soft-500">
          <span className="inline-flex items-center rounded-full border border-text-strong-950/15 bg-text-strong-950/[0.03] px-2.5 py-0.5 font-mono text-[11px] font-medium text-text-strong-950">
            {statusLabel}
          </span>
          <span aria-hidden="true" className="text-text-soft-400">
            /
          </span>
          <span>{meta.pillar.title}</span>
          {repoPath ? (
            <>
              <span aria-hidden="true" className="text-text-soft-400">
                ·
              </span>
              <a
                href={`${GITHUB_BLOB_URL}/${repoPath}`}
                target="_blank"
                rel="noreferrer"
                className="font-mono text-[12px] text-text-sub-600 underline decoration-text-strong-950/30 underline-offset-[0.18em] hover:decoration-text-strong-950"
              >
                {repoPath}
              </a>
            </>
          ) : null}
        </div>
      ) : null}
      <DocsTitle className={`${articleTypography.title} font-normal`}>{page.data.title}</DocsTitle>
      <DocsDescription className="text-paragraph-17 leading-[26px] text-text-soft-500">
        {page.data.description}
      </DocsDescription>
      <DocsBody>
        <MDX components={getMDXComponents()} />
      </DocsBody>
    </DocsPage>
  );
}

export async function generateStaticParams() {
  return source.generateParams();
}

export async function generateMetadata(props: { params: Promise<{ slug?: string[] }> }) {
  const params = await props.params;
  const page = source.getPage(params.slug);
  if (!page) notFound();

  return {
    title: page.data.title,
    description: page.data.description,
  };
}
