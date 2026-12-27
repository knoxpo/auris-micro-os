import { copyFile, mkdir, rm, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { Index } from 'flexsearch';
import { loader, type StaticSource } from 'fumadocs-core/source';
import { markdownPath, type Page } from '../src/model';
import { snippets } from '../src/snippets';
import { type GuideFile, asides, guideFiles, type PageData, versionsOf } from './guides';
import { highlightInner } from './highlight';
import { docsDir } from './paths';

/**
 * Render every page to `.source`, which Vite serves as it is: `reference.json` for the site, a
 * Markdown version of each page, and `llms.txt`, the list of them for AI agents.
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
    asides: await asides(entries),
    versions: versionsOf(changes),
    snippets: Object.fromEntries(
      Object.entries(snippets).map(([name, { code, language }]) => [
        name,
        highlightInner(code, language),
      ]),
    ),
  }),
);
for (const page of entries) {
  const file = join(output, markdownPath(page.url));
  await mkdir(dirname(file), { recursive: true });
  await writeFile(
    file,
    page.markdown.replace(/\]\((\/docs[^)#\s]*)/g, (_, url: string) => `](${markdownAddress(url)}`),
  );
}
await writeFile(
  join(output, 'llms.txt'),
  `# Auris Micro OS\n\n${entries
    .map((page) => `- [${page.title}](${markdownAddress(page.url)}): ${page.description}`)
    .join('\n')}\n`,
);

/** What a system needs to install the site as an app. */
const appIcons = [
  ['app-192.png', 192, 'any'],
  ['app-512.png', 512, 'any'],
  ['app-maskable-192.png', 192, 'maskable'],
  ['app-maskable-512.png', 512, 'maskable'],
] as const;
await mkdir(join(output, 'icons'));
for (const name of [...appIcons.map(([name]) => name), 'apple-touch-180.png'])
  await copyFile(join(docsDir, 'icons', name), join(output, 'icons', name));
await writeFile(
  join(output, 'manifest.webmanifest'),
  JSON.stringify({
    id: `${base}/`,
    name: 'Auris Micro OS',
    short_name: 'Auris',
    description: 'A small real-time operating system in Rust: its documentation, also without a network.',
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
console.log(`${pages.length} pages.`);
