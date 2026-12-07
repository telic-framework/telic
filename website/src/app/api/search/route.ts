import { source } from '@/lib/source';
import { createFromSource } from 'fumadocs-core/search/server';

// Pre-render the Orama search index statically at build time so search never
// depends on runtime filesystem tracing of repository Markdown outside website/.
export const revalidate = false;

export const { staticGET: GET } = createFromSource(source);
