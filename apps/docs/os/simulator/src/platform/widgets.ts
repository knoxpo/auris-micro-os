import { signal } from '@joinbud/delta';
import { service } from '@joinbud/di';
import type { Placeable, WidgetSize } from '../core/widgets.ts';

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
    const list = signal<readonly Widget[]>([{ id: 1, kind: 'clock', size: 'small' }, { id: 2, kind: 'calendar', size: 'small' }, { id: 3, kind: 'files', size: 'medium' }]);
    const editing = signal(false);
    /** The last change, for the eyes and for screen readers. `n` makes the same words twice two messages. */
    const said = signal({ n: 0, text: '' });
    const say = (text: string) => said.update(({ n }) => ({ n: n + 1, text }));
    return {
      list: list.asReadonly(), editing: editing.asReadonly(),
      said: said.asReadonly(), say,
      edit(on: boolean) { if (on !== editing.peek()) { say(''); editing.set(on); } },
      set: (next: readonly Widget[]) => list.set(next),
      remove: (id: number) => list.update((all) => all.filter((w) => w.id !== id)),
      /** The same list with one more, so the caller can check first that there is room. */
      with: (kind: WidgetKind): Widget[] => [...list.peek(), { id: Math.max(0, ...list.peek().map((w) => w.id)) + 1, kind, size: widgetSizes[kind][0] }],
    };
  },
  { name: 'Widgets', providedIn: 'root' },
);
