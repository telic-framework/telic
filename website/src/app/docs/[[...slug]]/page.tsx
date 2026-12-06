import { DocsBody, DocsDescription, DocsPage, DocsTitle } from 'fumadocs-ui/page';
import { notFound } from 'next/navigation';
import { getMDXComponents } from '@/../mdx-components';
import { GITHUB_BLOB_URL } from '@/lib/docs-map';
import { repoPathOf, source } from '@/lib/source';
import { articleTypography } from '@/offloop/article-typography';

export default async function Page(props: { params: Promise<{ slug?: string[] }> }) {
  const params = await props.params;
  const page = source.getPage(params.slug);
  if (!page) notFound();

  const MDX = page.data.body;
  const repoPath = repoPathOf(params.slug);

  return (
    <DocsPage
      toc={page.data.toc}
      full={page.data.full}
      container={{ className: 'min-w-0 max-w-full' }}
      article={{ className: 'min-w-0 max-w-full' }}
    >
      <DocsTitle className={`${articleTypography.title} font-normal`}>{page.data.title}</DocsTitle>
      <DocsDescription className="text-paragraph-17 leading-[26px] text-text-soft-500">
        {page.data.description}
      </DocsDescription>
      {repoPath ? (
        <p className="-mt-4 text-paragraph-13 text-text-soft-500">
          Rendered from{' '}
          <a
            href={`${GITHUB_BLOB_URL}/${repoPath}`}
            target="_blank"
            rel="noreferrer"
            className="font-mono text-[12px] text-text-sub-600 underline decoration-text-strong-950/30 underline-offset-[0.18em] hover:decoration-text-strong-950"
          >
            {repoPath}
          </a>{' '}
          in the repository. It describes the unreleased source tree.
        </p>
      ) : null}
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
