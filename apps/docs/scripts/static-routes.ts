import { copyFile, mkdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { markdownPath, type SiteData } from '../src/model';
import { docsDir } from './paths';

/** Give every page its own HTML file, so that a static host answers its address directly. */
const dist = join(docsDir, 'dist');
const { pages }: SiteData<unknown> = JSON.parse(
  await readFile(join(dist, 'reference.json'), 'utf8'),
);
const base = (process.env.DOCS_BASE ?? '/').replace(/\/$/, '');
const shell = join(dist, 'index.html');
const html = await readFile(shell, 'utf8');
for (const page of pages) {
  const directory = join(dist, page.url);
  await mkdir(directory, { recursive: true });
  const link = `<link rel="alternate" type="text/markdown" href="${base}${markdownPath(page.url)}" />`;
  await writeFile(
    join(directory, 'index.html'),
    html
      .replace(/<title>.*<\/title>/, () => `<title>${Bun.escapeHTML(page.title)} | Auris Micro OS</title>`)
      .replace(
        /(<meta name="description" content=")[^"]*/,
        (_, start: string) => start + Bun.escapeHTML(page.description),
      )
      .replace('</head>', `${link}</head>`),
  );
}
await copyFile(shell, join(dist, '404.html'));
console.log(`Wrote ${pages.length} static pages.`);
