import type { MetadataRoute } from 'next';
import { SITE_URL, docEntries, docUrl } from '@/lib/docs-map';

export default function sitemap(): MetadataRoute.Sitemap {
  return [
    {
      url: SITE_URL,
      changeFrequency: 'weekly',
      priority: 1,
    },
    ...docEntries.map((entry) => ({
      url: `${SITE_URL}${docUrl(entry.slug)}`,
      changeFrequency: 'weekly' as const,
      priority: entry.slug === '' || entry.slug === 'quick-start' ? 0.9 : 0.7,
    })),
  ];
}
