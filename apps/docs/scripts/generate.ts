import { copyFile, mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { Index } from 'flexsearch';
import { loader, type StaticSource } from 'fumadocs-core/source';
import meta from '../content/docs/meta.json';
import { markdownPath, type Page } from '@/lib/model';
import { phasesOf } from '@/data/roadmap';
import { snippets } from '@/data/snippets';
import { folderOf, type GuideFile, guideFiles, type PageData, versionsOf } from './guides';
import { highlightInner } from './highlight';
import { llmsFull, llmsList } from './llms';
import { docsDir, root } from './paths';

/**
 * Render every page to `.source`, which Vite serves as it is: `reference.json` for the site, a
 * Markdown version of each page, and for AI agents `llms.txt`, the list of them, and
 * `llms-full.txt`, all of them in one file.
 */
const source = loader({
  source: {
    files: (await guideFiles()) as StaticSource<{
      pageData: PageData;
      metaData: Extract<GuideFile, { type: 'meta' }>['data'];
    }>['files'],
  },
  baseUrl: '/docs',
});
const entries = source.getPages().map((page) => ({ ...page.data, url: page.url }));
if (new Set(entries.map((page) => page.url)).size !== entries.length)
  throw new Error('Two pages have the same address');

const index = new Index({ tokenize: 'forward' });
for (const [id, page] of entries.entries())
  index.add(id, [page.title, page.section, page.description, page.text].join(' '));
const search: Record<string, string> = {};
await index.export((key, data) => {
  search[key] = data;
});

const changes = entries.find((page) => page.url === '/docs/changelog');
if (!changes) throw new Error('There is no change log');

const output = join(docsDir, '.source');
/** The Markdown address of a page, below the path that the site is served from. */
const base = (process.env.DOCS_BASE ?? '/').replace(/\/$/, '');
const markdownAddress = (url: string) => base + markdownPath(url);
await rm(output, { recursive: true, force: true });
await mkdir(output, { recursive: true });
const pages = entries.map(
  ({ url, title, description, section, source, branch, code, toc, html }): Page => ({
    url,
    title,
    description,
    section,
    source,
    branch,
    code,
    toc,
    html,
  }),
);
await writeFile(
  join(output, 'reference.json'),
  JSON.stringify({
    pages,
    search,
    tree: source.getPageTree(),
    versions: versionsOf(changes),
    roadmap: phasesOf(await readFile(join(root, 'docs/roadmap.md'), 'utf8')),
    snippets: Object.fromEntries(
      Object.entries(snippets).map(([name, { code, language }]) => [
        name,
        highlightInner(code, language),
      ]),
    ),
  }),
);
/** The module of each page, from the folder that `guides.ts` gives it. */
const folders = new Map(meta.modules.map((module) => [folderOf(module), module.title]));
const agentPages = source.getPages().map((page) => ({
  url: page.url,
  title: page.data.title,
  description: page.data.description,
  module: folders.get(page.path.split('/')[0]),
  markdown: page.data.markdown.replace(
    /\]\((\/docs[^)#\s]*)/g,
    (_, url: string) => `](${markdownAddress(url)}`,
  ),
}));
for (const { url, markdown } of agentPages) {
  const file = join(output, markdownPath(url));
  await mkdir(dirname(file), { recursive: true });
  await writeFile(file, markdown);
}
// The order of the sidebar, with the change log at the end.
const order = [...JSON.stringify(meta.modules).matchAll(/[[,]"([a-z][a-z0-9/-]*)"(?=[,\]])/g)].map(
  ([, page]) => `/docs/${page}`.replace(/\/?index$/, ''),
);
const place = ({ url }: { url: string }) => (order.indexOf(url) + 1 || order.length + 1);
agentPages.sort((a, b) => place(a) - place(b));
await writeFile(join(output, 'llms.txt'), llmsList(agentPages));
await writeFile(join(output, 'llms-full.txt'), llmsFull(agentPages));

/** What a system needs to install the site as an app. */
const appIcons = [
  ['app-192.png', 192, 'any'],
  ['app-512.png', 512, 'any'],
  ['app-maskable-192.png', 192, 'maskable'],
  ['app-maskable-512.png', 512, 'maskable'],
] as const;
await mkdir(join(output, 'icons'));
for (const name of [...appIcons.map(([name]) => name), 'apple-touch-180.png', 'os-180.png', 'os-192.png', 'os-512.png'])
  await copyFile(join(docsDir, 'icons', name), join(output, 'icons', name));
// Vite does not serve the brand folder at the addresses that index.html would need while developing.
for (const name of ['auris-favicon-16.png', 'auris-color.svg'])
  await copyFile(join(docsDir, '../../brand/icons', name), join(output, 'icons', name));
await writeFile(
  join(output, 'manifest.webmanifest'),
  JSON.stringify({
    id: `${base}/`,
    name: 'Auris Micro OS',
    short_name: 'Auris',
    description: 'The small operating system below your product, and its documentation, also without a network.',
    lang: 'en',
    start_url: `${base}/`,
    scope: `${base}/`,
    display: 'standalone',
    background_color: '#171923',
    theme_color: '#171923',
    icons: appIcons.map(([name, size, purpose]) => ({
      src: `${base}/icons/${name}`,
      sizes: `${size}x${size}`,
      type: 'image/png',
      purpose,
    })),
    shortcuts: [
      { name: 'Documentation', url: `${base}/docs` },
      { name: 'Quick start', url: `${base}/docs/quick-start` },
    ],
  }),
);
// The simulation of Auris OS can be installed by itself, to see it on a whole screen.
await writeFile(
  join(output, 'os.webmanifest'),
  JSON.stringify({
    id: `${base}/os/simulator/`,
    name: 'Auris OS (coming soon)',
    short_name: 'Auris OS',
    description: 'The vision for the Auris OS desktop, as a simulation. Auris OS is coming soon.',
    lang: 'en',
    start_url: `${base}/os/simulator/`,
    scope: `${base}/os/`,
    display: 'standalone',
    background_color: '#04070B',
    theme_color: '#04070B',
    icons: [192, 512].map((size) => ({ src: `${base}/icons/os-${size}.png`, sizes: `${size}x${size}`, type: 'image/png', purpose: 'any maskable' })),
  }),
);
console.log(`${pages.length} pages.`);
