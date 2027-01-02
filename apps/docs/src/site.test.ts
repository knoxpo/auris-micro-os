import { expect, test } from 'bun:test';
import { Glob } from 'bun';
import { ais, questionAbout, questionAboutAuris } from '@/lib/ask';
import meta from '../content/docs/meta.json';
import cli from '@/data/cli-data.json';
import { program } from '@/lib/emulator';
import { play } from '@/lib/inheritance';
import { buttonEvents, overrun, rounds, usedBy } from '@/lib/reference';
import * as flows from '@/data/flows';
import { parts as boardParts, ways } from '@/components/boards';
import { beginLink, comeBack, fromDevice, fromPhone, leave } from '@/lib/link';
import { groups, systems } from '@/data/compare';
import { drawing } from '@/components/logo';
import { downloads, release, ways as installs } from '@/data/install';
import { deviceFor } from '@/data/simulator';
import { aboutPage, comparePage, domains, installPage, moved, parts, products, roadmapPage } from '@/data/products';
import { after, begin, press, running, step } from '@/lib/scheduler';
import { afterCut, phases } from '@/lib/update';
import { compared, programSize, variants } from '@/data/variants';

test('every link of the home and product pages leads somewhere', async () => {
  const known = new Set<string>(['/', '/docs/changelog', comparePage.url, installPage.url, roadmapPage.url, aboutPage.url, ...products.map(({ url }) => url)]);
  // Every address is in the list as text, however deep its folder is.
  for (const [, page] of JSON.stringify(meta.modules).matchAll(/[[,]"([a-z][a-z0-9/-]*)"(?=[,\]])/g))
    known.add(`/docs/${page}`.replace(/\/index$/, ''));
  const links: string[] = [];
  for await (const file of new Glob('**/*.{ts,tsx}').scan(import.meta.dir)) {
    if (file.endsWith('.test.ts')) continue;
    const text = await Bun.file(`${import.meta.dir}/${file}`).text();
    for (const [, url] of text.matchAll(/(?:to=|url[=:] ?|docs: |, )["'](\/[a-z][^"'#]*)/g)) links.push(url);
  }
  expect(links.length).toBeGreaterThan(40);
  expect(links.filter((url) => !known.has(url) && !url.startsWith('/dev/'))).toEqual([]);
});

test('each AI gets the whole question, or the reader pastes it', () => {
  expect(ais.map(({ name }) => name)).toEqual(['Claude', 'ChatGPT', 'Grok', 'Gemini', 'Perplexity']);
  for (const question of [questionAbout('/docs/drivers.md'), questionAboutAuris])
    for (const { url, paste } of ais) {
      const { protocol, searchParams } = new URL(url(encodeURIComponent(question)));
      expect(protocol).toBe('https:');
      expect(searchParams.get('q')).toBe(paste ? null : question);
    }
});

test('the logo that moves is the logo of the brand', async () => {
  for (const theme of ['dark', 'light']) {
    const brand = await Bun.file(`${import.meta.dir}/../../../brand/logos/auris-${theme}.svg`).text();
    for (const path of Object.values(drawing)) expect(brand).toContain(path);
  }
});

test('the parts of Micro OS are below it, and their old addresses lead there', () => {
  expect(domains.map(({ url }): string => url)).toEqual(['/micro-os', '/os', '/packages', '/marketplace']);
  // Auris OS is a vision until there is something to install. Its page shows a simulation, and must not read as a release.
  expect(products.find(({ name }) => name === 'Auris OS')).toMatchObject({ chip: 'Coming soon', title: 'Auris OS: coming soon' });
  expect(moved.map(({ from }) => from)).toEqual(['/kernel', '/drivers', '/cli', '/connect', '/ota']);
  for (const { url } of parts) expect(url).toStartWith('/micro-os/');
});

test('the preview of Auris OS starts on the device of the visitor', () => {
  expect([deviceFor(true, 390), deviceFor(true, 744), deviceFor(true, 1024), deviceFor(false, 390)]).toEqual(['phone', 'tablet', 'tablet', 'desktop']);
});

test('the pump runs at once, and the others go on after it', () => {
  const pressed = step(press(begin()));
  expect(pressed.past.at(-1)).toBe('pump');
  expect(running(after(pressed, 40))).not.toBe('pump');
});

test('with inheritance, the pump waits only for the thread that holds the mutex', () => {
  expect(play(true, 2).waited).toBe(play(true, 24).waited);
  expect(play(false, 24).waited - play(false, 2).waited).toBe(22);
  // Every thread gets all of its work done within the drawing.
  for (const inherits of [true, false])
    expect(play(inherits, 24).ran.filter((name) => name === 'sensor').length).toBe(24);
});

test('a power cut leaves the version that the bootloader would choose', () => {
  const at = (index: number) => afterCut(phases[index].from + 1).slot;
  expect([at(0), at(1), at(2), at(3)]).toEqual(['A', 'A', 'A', 'B']);
});

test('each step of a workflow goes between two parties that are shown', () => {
  for (const { parties, steps } of Object.values(flows))
    for (const { from, to } of steps) {
      expect(from).not.toBe(to);
      expect(Math.max(from, to)).toBeLessThan(parties.length);
    }
});

test('the pump does not go on without the phone that answers for it', () => {
  const away = leave(fromPhone(beginLink()));
  expect(away.device).toEqual({ on: false, version: 3 });
  expect(away.phone).toEqual({ on: true, version: 2 });
  expect(fromPhone(away)).toBe(away);
  expect(comeBack(away).phone).toEqual(away.device);
  // Switched on at the device, it goes on.
  expect(leave(fromDevice(beginLink())).device.on).toBe(true);
});

test('the parts of each variant fill its flash', () => {
  for (const { flash, parts } of Object.values(variants))
    expect(parts.reduce((sum, [, size]) => sum + size, 0)).toBe(flash);
  for (const row of compared) expect(row.length).toBe(6);
  // The parts of the real layouts fill the flash.
  for (const { flash, parts } of Object.values(variants)) expect(parts.reduce((sum, [, size]) => sum + size, 0)).toBe(flash);
  expect(Math.round(Number(/program +(\d+)/.exec(cli.report)?.[1]) / 1024)).toBe(programSize);
});

test('the comparison says something about each system in each row', () => {
  for (const row of groups.flatMap(({ rows }) => rows)) {
    expect(row.cells.length).toBe(systems.length + 1);
    expect([row.what, row.why, ...row.cells].every(Boolean)).toBe(true);
    if (row.score) expect(row.score.length).toBe(row.cells.length);
    // Nobody is ahead where the pages of a project said nothing.
    for (const [i, cell] of row.cells.entries())
      if (cell.startsWith('Not found')) expect(row.score?.[i] ?? null).toBeNull();
  }
});

test('each way to a board names parts that exist, and leaves the kernel alone', () => {
  for (const { needs } of ways) {
    for (const part of Object.keys(needs)) expect(boardParts).toContain(part);
    expect(needs.Kernel).toBeUndefined();
    expect(needs['Your program']).toBeUndefined();
  }
});

test('the install page has the commands of the guide, and the files that a release makes', async () => {
  const file = (path: string) => Bun.file(`${import.meta.dir}/../../../${path}`);
  expect(await file('CHANGELOG.md').text()).toContain(`\n## ${release.version}\n`);
  const guide = (await file('docs/install.md').text()).replaceAll('\\|', '|');
  for (const { command } of installs) expect(guide).toContain(command);
  const targets = [...(await file('scripts/release.py').text()).matchAll(/^    "(\w+-[\w-]+)": "/gm)];
  expect(targets.length).toBe(downloads.length);
  for (const [, target] of targets)
    expect(downloads.some(({ file }) => file.includes(`-${target}.`))).toBe(true);
});

test('the guides install the release of the install page, and need no copy of the repository', async () => {
  const docs = `${import.meta.dir}/../content/docs`;
  const installation = await Bun.file(`${docs}/installation.md`).text();
  for (const { command } of installs) expect(installation).toContain(command);
  expect(installation.includes('is not out yet')).toBe(!release.published);
  for await (const path of new Bun.Glob('**/*.md').scan(docs)) {
    const text = await Bun.file(`${docs}/${path}`).text();
    for (const [, tag] of text.matchAll(/(?:--tag |auris-micro-os", tag = ")v([\w.-]*\w)/g)) expect([path, tag]).toEqual([path, release.version]);
    if (path.startsWith('contributing/')) continue;
    expect([path, /git clone|<the repository>|\$AURIS|cargo build -p auris-cli|^auris .*--os-path/m.test(text)]).toEqual([path, false]);
  }
});

test('the pictures of the reference follow the code', async () => {
  // The highlighted lines of hello are the ones that use the name.
  const lines = program.split('\n');
  const source = await Bun.file(`${import.meta.dir}/demos/hello-parts.tsx`).text();
  const parts = [...source.matchAll(/name: '([\w:]+)',\n    lines: \[([\d, ]+)\]/g)];
  expect(parts.length).toBe(5);
  const uses: Record<string, RegExp> = { 'auris::main': /\bmain\b/, ThreadCx: /\bcx\b/ };
  for (const [, name, list] of parts) {
    const used = lines.flatMap((line, i) => (i && (uses[name] ?? new RegExp(`\\b${name}\\b`)).test(line) ? [i] : []));
    expect(list.split(',').map(Number)).toEqual(used);
  }
  expect(buttonEvents(40)).toEqual([]);
  expect(buttonEvents(1000).map(({ name }) => name)).toEqual(['Pressed', 'LongPressed', 'Released']);
  expect(rounds(30, true)[4]).toBe(400);
  expect(rounds(30, false)[4]).toBe(520);
  expect(overrun(usedBy(3), 1024)).toBe(false);
  expect(overrun(usedBy(4), 1024)).toBe(true);
});

test('a program that a page shows from its first line has all of it', async () => {
  let programs = 0;
  for await (const file of new Glob('**/*.md').scan(`${import.meta.dir}/../.source/docs`)) {
    const text = await Bun.file(`${import.meta.dir}/../.source/docs/${file}`).text();
    for (const [block] of text.matchAll(/^```rust[\s\S]*?^```/gm)) {
      if (!block.includes('#![no_std]') || !block.includes('#[auris::main')) continue;
      programs++;
      if (!block.includes('#![no_main]')) throw new Error(`A program in ${file} has #![no_std], but not #![no_main]`);
    }
  }
  expect(programs).toBeGreaterThan(1);
});

test('names on the pages lead to headings that exist', async () => {
  const { pages } = await Bun.file(`${import.meta.dir}/../.source/reference.json`).json();
  const all = new Map<string, string>(pages.map(({ url, html }: { url: string; html: string }) => [url, html]));
  let links = 0;
  for (const html of all.values())
    for (const [, url, id] of html.matchAll(/class="au-api" href="([^"#]+)#([^"]+)"/g)) {
      links++;
      expect(all.get(url)).toContain(`id="${id}"`);
    }
  expect(links).toBeGreaterThan(200);
  // So do the links of the pictures and the product pages.
  for (const file of ['demos/hello-parts.tsx', 'pages/products/micro-os.tsx'])
    for (const [, url, id] of (await Bun.file(`${import.meta.dir}/${file}`).text()).matchAll(/"?'?(\/docs\/[\w/-]+)#([\w-]+)/g))
      expect(all.get(url)).toContain(`id="${id}"`);
});

test('the files for AI agents have every page once', async () => {
  const read = (name: string) => Bun.file(`${import.meta.dir}/../.source/${name}`).text();
  const [list, full, { pages }] = [await read('llms.txt'), await read('llms-full.txt'), JSON.parse(await read('reference.json'))];
  for (const { url } of pages as { url: string }[]) {
    const address = `https://auris.knoxpo.com${url}`;
    expect(list.split(`](${address}${url === '/docs' ? '/index' : ''}.md): `).length).toBe(2);
    expect(full.split(`\nSource: ${address}\n`).length).toBe(2);
  }
  expect(full).not.toContain('](/docs');
});
