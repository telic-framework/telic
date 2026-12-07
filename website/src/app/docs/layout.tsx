import { DocsLayout } from 'fumadocs-ui/layouts/docs';
import type { ReactNode } from 'react';
import { TelicLogo } from '@/components/brand';
import { GITHUB_URL } from '@/lib/docs-map';
import { pageTree } from '@/lib/source';

export default function Layout({ children }: { children: ReactNode }) {
  return (
    <DocsLayout
      tree={pageTree}
      tabMode="top"
      nav={{
        title: <TelicLogo />,
        url: '/',
      }}
      sidebar={{
        defaultOpenLevel: 1,
      }}
      containerProps={{
        className: 'min-w-0 max-w-full overflow-x-clip',
      }}
      githubUrl={GITHUB_URL}
    >
      {children}
    </DocsLayout>
  );
}
