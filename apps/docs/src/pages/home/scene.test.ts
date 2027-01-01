import { expect, test } from 'bun:test';
import { moments, steps } from './scene';
import { boardFile, lampProgram } from '@/data/scene-files';

test('the scene goes through all steps once, in order, in less than a minute', () => {
  const order = moments.map(({ step }) => step);
  expect([...new Set(order)]).toEqual(steps.map((_, i) => i));
  expect(order).toEqual([...order].sort((a, b) => a - b));
  const seconds = moments.reduce((sum, { wait }) => sum + wait, 0) / 1000;
  expect(seconds).toBeGreaterThan(30);
  expect(seconds).toBeLessThan(60);
});

test('no command in the scene fails, and it ends with a running board', () => {
  expect(moments.flatMap(({ lines }) => lines).filter(({ kind }) => kind === 'error')).toEqual([]);
  expect(moments.at(-1)).toMatchObject({ board: 'runs', wired: true, pressed: false });
  expect(moments.some(({ pressed }) => pressed)).toBe(true);
});

test('the program uses the devices that the board file names', () => {
  const devices = [...boardFile.matchAll(/^\[devices\.(\w+)\]$/gm)].map(([, name]) => name);
  expect(devices).toEqual(['start', 'lamp']);
  for (const name of devices) expect(lampProgram).toContain(`board.${name}.`);
});
