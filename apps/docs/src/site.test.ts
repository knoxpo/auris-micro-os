import { expect, test } from 'bun:test';
import { Glob } from 'bun';
import meta from '../content/docs/meta.json';
import { products } from './products';
import { after, begin, press, running, step } from './scheduler';
import { afterCut, phases } from './update';

test('every link of the home and product pages leads somewhere', async () => {
  const known = new Set<string>(['/', ...products.map(({ url }) => url)]);
  for (const { sections } of meta.modules)
    for (const { pages } of sections)
      for (const page of pages) known.add(`/docs/${page}`.replace(/\/index$/, ''));
  const links: string[] = [];
  for await (const file of new Glob('**/*.{ts,tsx}').scan(import.meta.dir)) {
    if (file.endsWith('.test.ts')) continue;
    const text = await Bun.file(`${import.meta.dir}/${file}`).text();
    for (const [, url] of text.matchAll(/(?:to=|url[=:] ?|docs: |, )["'](\/[a-z][^"'#]*)/g)) links.push(url);
  }
  expect(links.length).toBeGreaterThan(40);
  expect(links.filter((url) => !known.has(url) && !url.startsWith('/dev/'))).toEqual([]);
});

test('the pump runs at once, and the others go on after it', () => {
  const pressed = step(press(begin()));
  expect(pressed.past.at(-1)).toBe('pump');
  expect(running(after(pressed, 40))).not.toBe('pump');
});

test('a power cut leaves the version that the bootloader would choose', () => {
  const at = (index: number) => afterCut(phases[index].from + 1).slot;
  expect([at(0), at(1), at(2), at(3)]).toEqual(['A', 'A', 'A', 'B']);
});
