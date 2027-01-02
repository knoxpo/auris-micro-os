/** What arranging needs to know about a file or folder. */
export interface Item { name: string; children?: readonly unknown[]; text?: string; modified: string }
export type Sort = 'name' | 'date' | 'size' | 'kind';
export type Grouping = 'none' | 'kind' | 'date';
export interface Arrangement { sort: Sort; reverse: boolean; group: Grouping }

const kinds: Record<string, string> = { md: 'Markdown', txt: 'Text', csv: 'Table', png: 'Image', jpg: 'Image', svg: 'Image', json: 'Data' };
export const kind = (item: Item) => {
  if (item.children) return 'Folder';
  const end = item.name.lastIndexOf('.');
  const type = end > 0 ? item.name.slice(end + 1) : '';
  return kinds[type.toLowerCase()] ?? (type ? `${type.toUpperCase()} file` : 'File');
};
/** Bytes of a file. A folder counts what is directly in it. */
export const weight = (item: Item) => item.children?.length ?? new TextEncoder().encode(item.text ?? '').length;

const DAY = 86_400_000;
const startOfDay = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
export function age(modified: string, now: Date): string {
  const at = new Date(modified);
  const days = Math.round((startOfDay(now) - startOfDay(at)) / DAY);
  if (days <= 0) return 'Today';
  if (days === 1) return 'Yesterday';
  if (days <= 7) return 'Previous 7 days';
  if (days <= 30) return 'Previous 30 days';
  return at.toLocaleDateString('en', { month: 'long', year: 'numeric' });
}

const byName = (a: Item, b: Item) => a.name.localeCompare(b.name, undefined, { numeric: true });
const newest = (a: Item, b: Item) => Date.parse(b.modified) - Date.parse(a.modified);
const order: Record<Sort, (a: Item, b: Item) => number> = {
  name: byName, date: newest, size: (a, b) => weight(b) - weight(a), kind: (a, b) => kind(a).localeCompare(kind(b)),
};

/** Folders come first in every order. Names and kinds run from A, dates from the newest, sizes from the largest; `reverse` turns that round. */
export function arrange<T extends Item>(items: readonly T[], { sort, reverse, group }: Arrangement, now: Date): { label: string; items: T[] }[] {
  const sorted = [...items].sort((a, b) => Number(!!b.children) - Number(!!a.children) || (reverse ? -1 : 1) * order[sort](a, b) || byName(a, b));
  if (group === 'none') return sorted.length ? [{ label: '', items: sorted }] : [];
  const label = (item: T) => (group === 'kind' ? kind(item) : age(item.modified, now));
  // Groups keep their own fixed order: folders and then kinds from A, or the newest first.
  const first = [...items].sort(group === 'kind' ? (a, b) => Number(!!b.children) - Number(!!a.children) || order.kind(a, b) : newest);
  return [...new Set(first.map(label))].map((l) => ({ label: l, items: sorted.filter((item) => label(item) === l) }));
}
