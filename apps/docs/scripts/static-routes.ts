import { copyFile, mkdir, readdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { markdownPath, type SiteData } from '@/lib/model';
import { aboutPage, comparePage, installPage, moved, products, roadmapPage } from '@/data/products';
import { docsDir } from './paths';
import { worker } from './worker';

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
const own = [...products, comparePage, installPage, roadmapPage, aboutPage];
for (const { url, title, description } of own) await write(url, title, description);
// The old addresses open the same page. A search engine learns the new one.
for (const { from, url, title, description } of moved)
  await write(from, title, description, `<link rel="canonical" href="https://auris.knoxpo.com${url}" />`);
await copyFile(shell, join(dist, '404.html'));

// The files that the site needs without a network. The pages are all in reference.json. Of the
// fonts, only the Latin ones: a browser asks for the others when a page has their letters.
const assets = (await readdir(join(dist, 'assets')))
  .filter((name) => !name.endsWith('.woff2') || /-latin-wght-/.test(name))
  .map((name) => `assets/${name}`);
const keep = ['', 'os/simulator/index.html', 'reference.json', 'manifest.webmanifest', 'icons/app-192.png', 'os.webmanifest', 'icons/os-192.png', ...assets];
const version = new Bun.CryptoHasher('sha256').update(html);
for (const file of keep) if (file) version.update(file).update(await Bun.file(join(dist, file)).bytes());
await writeFile(
  join(dist, 'sw.js'),
  worker(`${base}/`, version.digest('hex').slice(0, 12), keep),
);
console.log(`Wrote ${pages.length + own.length + moved.length} static pages.`);
