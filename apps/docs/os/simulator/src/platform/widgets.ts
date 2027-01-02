import { signal } from '@joinbud/delta';
import { service } from '@joinbud/di';
import { pageOf, pagesOf, type Placeable, tidy, type WidgetSize } from '../core/widgets.ts';
import { own } from './people.ts';

/** Every kind, with the sizes it has a layout for. The first is the size it is added in. */
export const widgetSizes = {
  clock: ['small', 'medium'],
  calendar: ['small', 'medium', 'large'],
  files: ['medium', 'large'],
  recent: ['small'],
  notices: ['small', 'medium'],
} as const satisfies Record<string, readonly WidgetSize[]>;
export type WidgetKind = keyof typeof widgetSizes;
export interface Widget extends Placeable { kind: WidgetKind }

/** One list for every screen. For now: in memory until there is storage, like Settings. */
export const Widgets = service(
  () => {
    const list = own<readonly Widget[]>(() => [{ id: 1, kind: 'clock', size: 'small' }, { id: 2, kind: 'calendar', size: 'small' }, { id: 3, kind: 'files', size: 'medium' }]);
    const editing = signal(false);
    /** The page of a phone's home screen that is in view. */
    const page = signal(0);
    /** Closes up empty pages, and keeps the same page in view under its new number. */
    const close = (next: readonly Widget[]) => {
      const kept = tidy(next);
      page.set(Math.min(new Set([0, ...next.map(pageOf)].filter((n) => n < page.peek())).size, pagesOf(kept) - 1));
      return kept;
    };
    /** The last change, for the eyes and for screen readers. `n` makes the same words twice two messages. */
    const said = signal({ n: 0, text: '' });
    const say = (text: string) => said.update(({ n }) => ({ n: n + 1, text }));
    return {
      list: list.value, editing: editing.asReadonly(),
      said: said.asReadonly(), say,
      page: page.asReadonly(), turn: (to: number) => page.set(to),
      /** Pages that became empty stay while somebody edits, so that nothing moves under the finger. */
      edit(on: boolean) { if (on !== editing.peek()) { say(''); editing.set(on); if (!on) list.update(close); } },
      set: (next: readonly Widget[]) => list.set(editing.peek() ? next : close(next)),
      remove(id: number) { this.set(list.value.peek().filter((w) => w.id !== id)); },
      /** The same list with one more, so the caller can check first that there is room. */
      with: (kind: WidgetKind, on = 0): Widget[] => [...list.value.peek(), { id: Math.max(0, ...list.value.peek().map((w) => w.id)) + 1, kind, size: widgetSizes[kind][0], page: on }],
    };
  },
  { name: 'Widgets', providedIn: 'root' },
);
