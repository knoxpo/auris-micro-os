import { copyFile, mkdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { markdownPath, type SiteData } from '../src/model';
import { products } from '../src/products';
import { docsDir } from './paths';

/** Give every page its own HTML file, so that a static host answers its address directly. */
const dist = join(docsDir, 'dist');
const { pages }: SiteData<unknown> = JSON.parse(
  await readFile(join(dist, 'reference.json'), 'utf8'),
);
const base = (process.env.DOCS_BASE ?? '/').replace(/\/$/, '');
const shell = join(dist, 'index.html');
const html = await readFile(shell, 'utf8');
async function write(url: string, title: string, description: string, head = '') {
  const directory = join(dist, url);
  await mkdir(directory, { recursive: true });
  await writeFile(
    join(directory, 'index.html'),
    html
      .replace(/<title>.*<\/title>/, () => `<title>${Bun.escapeHTML(title)}</title>`)
      .replace(
        /(<meta name="description" content=")[^"]*/,
        (_, start: string) => start + Bun.escapeHTML(description),
      )
      .replace('</head>', () => `${head}</head>`),
  );
}
for (const page of pages) {
  const link = `<link rel="alternate" type="text/markdown" href="${base}${markdownPath(page.url)}" />`;
  await write(page.url, `${page.title} | Auris Micro OS`, page.description, link);
}
for (const { url, title, description } of products) await write(url, title, description);
await copyFile(shell, join(dist, '404.html'));
console.log(`Wrote ${pages.length + products.length} static pages.`);
