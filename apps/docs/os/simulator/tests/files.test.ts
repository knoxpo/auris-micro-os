import { expect, test } from 'bun:test';
import { age, arrange, type Arrangement, kind } from '../src/core/files.ts';

const now = new Date(2027, 0, 10, 9);
const at = (days: number) => new Date(2027, 0, 10 - days, 8).toISOString();
const items = [
  { name: 'b10.md', text: 'four', modified: at(0) }, { name: 'b2.md', text: 'é', modified: at(3) },
  { name: 'a.txt', text: 'sixsix', modified: at(60) }, { name: 'Old', children: [1, 2], modified: at(20) }, { name: 'New', children: [], modified: at(1) },
];
const names = (a: Partial<Arrangement>) => arrange(items, { sort: 'name', reverse: false, group: 'none', ...a }, now).map((g) => `${g.label}:${g.items.map((i) => i.name).join()}`).join(' ');

test('every order keeps folders first', () => {
  expect(names({})).toBe(':New,Old,a.txt,b2.md,b10.md');
  expect(names({ reverse: true })).toBe(':Old,New,b10.md,b2.md,a.txt');
  expect(names({ sort: 'date' })).toBe(':New,Old,b10.md,b2.md,a.txt');
  expect(names({ sort: 'size' })).toBe(':Old,New,a.txt,b10.md,b2.md');
  expect(names({ sort: 'kind' })).toBe(':New,Old,b2.md,b10.md,a.txt');
});

test('groups keep their own order whatever the sorting, and lose nothing', () => {
  expect(names({ group: 'kind', reverse: true })).toBe('Folder:Old,New Markdown:b10.md,b2.md Text:a.txt');
  expect(names({ group: 'date' })).toBe('Today:b10.md Yesterday:New Previous 7 days:b2.md Previous 30 days:Old November 2026:a.txt');
  expect(arrange([], { sort: 'name', reverse: false, group: 'kind' }, now)).toEqual([]);
});

test('kinds and ages', () => {
  expect([kind({ name: '.env', modified: '' }), kind({ name: 'x.PNG', modified: '' }), kind({ name: 'x.rs', modified: '' })]).toEqual(['File', 'Image', 'RS file']);
  expect(age(at(-1), now)).toBe('Today');
});
