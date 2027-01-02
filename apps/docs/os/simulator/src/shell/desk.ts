import { signal } from '@joinbud/delta';
import { inject, service } from '@joinbud/di';
import { flushSync } from 'react-dom';
import { type AppId, catalog } from '../apps/catalog.tsx';
import type { Rect, Snap } from '../core/wm.ts';
import { own } from '../platform/people.ts';
import { Runtime } from '../platform/runtime.ts';
import { Spaces } from '../platform/spaces.ts';
import { Widgets } from '../platform/widgets.ts';

/** `bounds` is the floating place the user chose. Snapping and small screens never overwrite it. */
export interface WindowState { bounds?: Rect; snap?: Snap; minimised?: boolean; /** The workspace it is on. */ space?: number; /** When it last came to the front. */ used?: Date }

/** The overview, the search over every app, or on a phone the drawer that they are kept in. */
type Over = 'overview' | 'launcher' | 'drawer' | null;

/** Which apps are open, in what order (front-most last), on which workspace, and where. For now: one window per app. */
export const Desk = service(
  () => {
    const runtime = inject(Runtime);
    const spaces = inject(Spaces);
    const widgets = inject(Widgets);
    /** Windows of the current workspace always come last, so the last one is in front on every screen. */
    const order = signal<readonly AppId[]>([]);
    /** Each person's windows open where that person left them. */
    const places = own<Readonly<Partial<Record<AppId, WindowState>>>>(() => ({}));
    const windows = places.value;
    const space = signal(spaces.list.peek()[0]!.id);
    /** Phone only: the home screen is in front of every app. */
    const home = signal(true);
    /** What covers the desktop right now. */
    const over = signal<Over>(null);
    const set = (id: AppId, change: WindowState) => places.update((all) => ({ ...all, [id]: { ...all[id], ...change } }));
    const instance = (id: AppId) => runtime.ids.peek().find((i) => i.startsWith(`${id}#`));
    const sort = (all: readonly AppId[]) => {
      const here = (id: AppId) => windows.peek()[id]?.space === space.peek();
      return [...all.filter((id) => !here(id)), ...all.filter(here)];
    };
    const go = (id: number) => { if (id !== space.peek()) { space.set(id); order.update(sort); } };
    const show = (what: Over) => { over.set(what); if (what) widgets.edit(false); };
    const move = (id: AppId, to: number) => { set(id, { space: to }); order.update((all) => sort([...all.filter((a) => a !== id), id])); };

    return {
      order: order.asReadonly(), windows, space: space.asReadonly(), home: home.asReadonly(), over: over.asReadonly(),
      injector(id: AppId) { const i = instance(id); return i ? runtime.injector(i) : undefined; },
      unsaved(id: AppId) { const i = instance(id); return i ? runtime.unsaved(i) : undefined; },
      /** Starts the app if needed, goes to the workspace it is on, and brings it to the front. */
      open(id: AppId) {
        if (!instance(id)) { runtime.launch(id, catalog[id].providers); set(id, { space: space.peek() }); }
        go(windows.peek()[id]!.space!);
        set(id, { minimised: false, used: new Date() });
        if (order.peek().at(-1) !== id) order.update((all) => [...all.filter((a) => a !== id), id]);
        home.set(false);
        widgets.edit(false);
        show(null);
      },
      /** Closes without asking about unsaved work. Everything the user presses goes through Session.close. */
      drop(id: AppId) {
        const running = instance(id);
        if (!running) return;
        // Unmount first: a mounted view must not read a disposed app scope.
        flushSync(() => { order.update((all) => all.filter((a) => a !== id)); });
        // It opens again where it was, but floating.
        set(id, { snap: undefined, minimised: false, space: undefined });
        runtime.terminate(running);
      },
      /** Also goes to the back, so a phone screen does not show it first. */
      minimise(id: AppId) {
        set(id, { minimised: true });
        order.update((all) => sort([id, ...all.filter((a) => a !== id)]));
      },
      /** Moves a window: to free bounds, into a slot, or with no slot back to its own bounds. */
      place: (id: AppId, { bounds, snap }: { bounds?: Rect; snap?: Snap }) => set(id, { snap, ...(bounds && { bounds }) }),
      toggleMaximised: (id: AppId) => set(id, { snap: windows.peek()[id]?.snap === 'full' ? undefined : 'full' }),
      goHome() { home.set(true); show(null); },
      show, go, move,
      /** The workspace to the left or right, if there is one. */
      step(by: -1 | 1) {
        const all = spaces.list.peek();
        const to = all[all.findIndex((s) => s.id === space.peek()) + by];
        if (to) go(to.id);
      },
      /** Its windows go to `to` first, so nothing is ever left on a workspace that is gone. */
      removeSpace(id: number, to: number) {
        for (const app of order.peek()) if (windows.peek()[app]?.space === id) move(app, to);
        if (space.peek() === id) go(to);
        spaces.remove(id);
      },
    };
  },
  { name: 'Desk' },
);
