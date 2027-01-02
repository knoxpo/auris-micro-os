import { expect, test } from 'bun:test';
import { Glob } from 'bun';

// The folder boundaries that let these become packages, and core become native, later.
const root = `${import.meta.dir}/..`;
const forbidden: Record<string, RegExp> = {
  core: /^(?!\.\/)/, // nothing outside core
  prism: /\/(platform|shell|apps)\//,
  platform: /\/(shell|apps)\/|^react/,
  apps: /\/shell\/|\/platform\/storage/,
};

test('folders only import what they are allowed to', async () => {
  const broken: string[] = [];
  for (const [folder, rule] of Object.entries(forbidden))
    for await (const path of new Glob(`src/${folder}/**/*.{ts,tsx}`).scan(root)) {
      const source = await Bun.file(`${root}/${path}`).text();
      for (const [, target] of source.matchAll(/(?:from|import)\s*\(?\s*'([^']+)'/g)) if (rule.test(target!)) broken.push(`${path} -> ${target}`);
    }
  expect(broken).toEqual([]);
});
