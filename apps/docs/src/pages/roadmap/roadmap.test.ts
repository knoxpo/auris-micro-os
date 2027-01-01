import { expect, test } from 'bun:test';
import { join } from 'node:path';
import { root } from '../../../scripts/paths';
import { arrives, growthAt, pieces } from './growing-mark';
import { count, journey, phasesOf } from '@/data/roadmap';
import { step } from './watch-mouse';

const text = await Bun.file(join(root, 'docs/roadmap.md')).text();
const phases = phasesOf(text);

test('the page has every item of the roadmap once, in the order of the journey', () => {
  expect(phases.map(({ id }): string => id)).toEqual(journey.map(({ id }) => id));
  const items = phases.flatMap(({ items }) => items);
  expect(items.length).toBe(text.match(/^- \[[ x]\] /gm)?.length ?? 0);
  expect(count(items, 'Done')).toBe(text.match(/^- \[x\] /gm)?.length ?? 0);
  for (const { title } of items) expect(title).not.toMatch(/\*\*|`|\]\(|Done when|Proof:|^\s*$/);
});

test('an eye gets to the mouse without a jump, at any frame rate', () => {
  const after = (frames: number) => {
    const eye = { at: 0, speed: 0, to: 1 };
    let last = 0;
    for (let i = 0; i < frames; i++) {
      step(eye, 15, 0.2 / frames);
      expect(eye.at).toBeGreaterThanOrEqual(last);
      expect(eye.at).toBeLessThan(1);
      last = eye.at;
    }
    return eye.at;
  };
  expect(after(12)).toBeCloseTo(after(24), 6);
});

test('the table of the roadmap counts what is ticked', () => {
  // The table leaves out the points to leave M1, which it names beside the number.
  for (const { id, items } of phases.filter(({ id }) => id !== 'M1')) {
    const row = new RegExp(`^\\| ${id}\\b[^|]*\\| (\\d+) of (\\d+) \\|`, 'm').exec(text);
    if (row) expect([id, Number(row[1]), Number(row[2])]).toEqual([id, count(items, 'Done'), items.length]);
  }
});

test('an item knows if it is done, partly done or planned', () => {
  const rest = journey.filter(({ id }) => id !== 'M0').map(({ id }) => `## ${id} x\n- [ ] x\n`).join('');
  const [first] = phasesOf(
    `## M0 Facts\n- [x] **0.1 A [b](c.md).**\n  Done when: d\n- [ ] E. *Partly done.* The [f](g.md)\n- [ ] H\n\n  Partly done: i\n- [ ] J\n${rest}`,
  );
  expect(first.items).toEqual([
    { title: '0.1 A b', state: 'Done' },
    { title: 'E', state: 'Partly' },
    { title: 'H', state: 'Partly' },
    { title: 'J', state: 'Planned' },
  ]);
  expect(() => phasesOf('## M0 Facts\n- [x] x\n')).toThrow('no phase M1');
  expect(() => phasesOf(`${text}\n## M11 More\n- [ ] x\n`)).toThrow('M11');
});

test('Auris only ever grows, and is the exact mark from M3 on', () => {
  let last = growthAt(0);
  for (let place = 0.05; place <= journey.length; place += 0.05) {
    const next = growthAt(place);
    expect(next.width).toBeGreaterThanOrEqual(last.width);
    expect(next.full).toBeGreaterThanOrEqual(last.full);
    for (const piece of pieces) expect(next.grown[piece]).toBeGreaterThanOrEqual(last.grown[piece]);
    last = next;
  }
  for (let index = 3; index < journey.length; index++) expect(growthAt(index)).toMatchObject({ width: 1, full: 1 });
  // Each piece is whole at its phase, and not there at the one before.
  for (const piece of pieces) {
    expect(growthAt(arrives(piece)).grown[piece]).toBe(1);
    expect(growthAt(arrives(piece) - 1).grown[piece]).toBe(0);
  }
});
