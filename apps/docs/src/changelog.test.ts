import { expect, test } from 'bun:test';
import { join } from 'node:path';
import { publishLinks, readChangelog, versionsOf } from '../scripts/guides';
import { root } from '../scripts/paths';
import { shownVersion, type TocEntry } from './model';

/** The page of a change log, as far as the versions need it. */
function page(text: string) {
  const html = Bun.markdown.html(readChangelog(text).body, { headings: { ids: true } });
  const toc = Array.from(
    html.matchAll(/<h([23]) id="([^"]+)">([^<]+)/g),
    ([, depth, id, title]): TocEntry => ({ depth: Number(depth), url: `#${id}`, title }),
  );
  return { html, toc };
}

const next = '## 0.1.0-preview.2\n\nNot released yet, unless it is out.\n\n### Kernel\n\n- x\n\n';
const given = '## 0.1.0-preview.1\n\nNever released.\n\n### Kernel\n\n- x\n\n';
const first = '## 0.0.9\n\nReleased 5 January 2027.\n\n### Kernel\n\n- x\n';

test('each version has its state and its own address', () => {
  const versions = versionsOf(page(`# Changelog\n\n## Unreleased\n\n${next}${given}${first}`));
  expect(versions).toEqual([
    { name: '0.1.0-preview.2', url: '/docs/changelog#010-preview2', state: 'Not released yet', released: false },
    { name: '0.1.0-preview.1', url: '/docs/changelog#010-preview1', state: 'Never released', released: false },
    { name: '0.0.9', url: '/docs/changelog#009', state: 'Released 5 January 2027', released: true },
  ]);
  // The header names what is out. Before the first release, it names what comes next.
  expect(shownVersion(versions)?.name).toBe('0.0.9');
  expect(shownVersion(versions.slice(0, 1))?.released).toBe(false);
  expect(shownVersion(versions.slice(1, 2))).toBeUndefined();
});

test('a version without a line about its release is an error', () => {
  const text = `# Changelog\n\n## Unreleased\n\n${first}`;
  expect(() => versionsOf(page(text.replace('Released 5', 'On 5')))).toThrow('0.0.9 is released');
  // The state is that of the version itself, and not of the one below it.
  expect(() => versionsOf(page(`# Changelog\n\n## Unreleased\n\n## 0.1.0\n\n${first}`))).toThrow('0.1.0 is');
});

test('an empty list of changes says so', () => {
  expect(readChangelog(`# Changelog\n\n## Unreleased\n\n${first}`).body).toContain('## Unreleased\n\nNothing yet.\n\n## 0.0.9');
  expect(readChangelog('# Changelog\n\n## Unreleased\n').body).toContain('Nothing yet.');
  expect(readChangelog('# Changelog\n\n## Unreleased\n\n### Kernel\n').body).not.toContain('Nothing yet.');
});

test('links get their address, and code that looks like one stays', async () => {
  const path = join(root, 'CHANGELOG.md');
  const code = '`a](b)` and ``a`](b)``\n\n```\n[a](b)\n```\n';
  const text = `[t](docs/install.md "Title") and [t](docs/install.md)\n${code}`;
  const address = 'https://github.com/knoxpo/auris-micro-os/blob/main/docs/install.md';
  expect(await publishLinks(text, path, new Map())).toBe(
    `[t](${address} "Title") and [t](${address})\n${code}`,
  );
  const steps = '\n```steps A title\n1. A [t](docs/install.md)\n```\n';
  expect(await publishLinks(steps + code + steps, path, new Map())).toBe(
    (steps + code + steps).replaceAll('docs/install.md', address),
  );
  expect(publishLinks('[t](docs/gone.md)', path, new Map())).rejects.toThrow('Broken link');
});
