import { useDeltaValue } from '@joinbud/delta-react';
import { InjectionProvider, useInject } from '@joinbud/react';
import { type FocusEvent, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { type AppId, catalog } from '../apps/catalog.tsx';
import { type Card, clamp, GAP, type Insets, type Mode, type Rect, type Size, slot, type Snap, spread } from '../core/wm.ts';
import { Runtime } from '../platform/runtime.ts';
import { Settings } from '../platform/settings.ts';
import { Spaces } from '../platform/spaces.ts';
import { Widgets } from '../platform/widgets.ts';
import type { DockEdge } from '../prism/tokens.ts';
import { play } from '../prism/motion.ts';
import { Wallpaper } from '../prism/Wallpaper.tsx';
import { Desk } from './desk.ts';
import { Dock } from './Dock.tsx';
import { paintEdge } from './edge.ts';
import { Home, HomeBar, NavButtons } from './Home.tsx';
import { useAppMenu } from './app-menu.tsx';
import { Launcher } from './Launcher.tsx';
import { MenuBar } from './MenuBar.tsx';
import { Overview, STRIP } from './Overview.tsx';
import { Session } from './session.ts';
import { Status } from './Status.tsx';
import { Canvas, desktopGrid, focusHome, phoneGrid, WidgetTray } from './Widgets.tsx';
import { WindowFrame } from './WindowFrame.tsx';

/** Space the dock takes from its edge, including its own margin. */
const DOCK = 78;

/** What is left for windows once the menu bar and the dock have their place. */
function workArea(bar: number, { width, height }: Size, safe: Insets, dock: DockEdge): Rect {
  const inset = { top: safe.top + bar, left: safe.left + GAP, right: safe.right + GAP, bottom: safe.bottom + GAP };
  inset[dock] += dock === 'top' ? DOCK : DOCK - GAP;
  return { x: inset.left, y: inset.top, width: width - inset.left - inset.right, height: height - inset.top - inset.bottom };
}

/** Where each app first opens, as fractions of the work area. Used until the user moves it. */
const places: Record<AppId, { x: number; y: number; w: number; h: number; max: [number, number] }> = {
  files: { x: 0.05, y: 0.05, w: 0.66, h: 0.74, max: [920, 600] },
  settings: { x: 0.95, y: 0.93, w: 0.54, h: 0.8, max: [740, 640] },
  editor: { x: 0.5, y: 0.3, w: 0.55, h: 0.7, max: [760, 560] },
  terminal: { x: 0.25, y: 0.8, w: 0.5, h: 0.55, max: [680, 420] },
  monitor: { x: 0.75, y: 0.15, w: 0.5, h: 0.6, max: [700, 480] },
};
function opening(id: AppId, area: Rect): Rect {
  const { x, y, w, h, max } = places[id];
  const width = Math.round(Math.min(max[0], area.width * w));
  const height = Math.round(Math.min(max[1], area.height * h));
  return { x: Math.round(area.x + (area.width - width) * x), y: Math.round(area.y + (area.height - height) * y), width, height };
}

/** Where the dragged window will land. It glides from slot to slot. */
const SnapPreview = ({ rect: { x, y, width, height } }: { rect: Rect }) => <div className="snap-preview" style={{ left: x, top: y, width, height }} />;

export function Shell({ mode, size, safe, keyboard, scheme, touch, framed, active }: { mode: Mode; size: Size; safe: Insets; keyboard: number; scheme: 'light' | 'dark'; touch: boolean; framed: boolean; /** False while locked or asleep: everything stays as it is, out of reach. */ active: boolean }) {
  const desk = useInject(Desk);
  const runtime = useInject(Runtime);
  const prefs = useDeltaValue(useInject(Settings).prefs);
  const order = useDeltaValue(desk.order);
  const windows = useDeltaValue(desk.windows);
  const home = useDeltaValue(desk.home);
  const space = useDeltaValue(desk.space);
  const over = useDeltaValue(desk.over);
  const spaces = useDeltaValue(useInject(Spaces).list);
  const session = useInject(Session);
  const apps = useAppMenu();
  const ids = useDeltaValue(runtime.ids);
  const widgets = useInject(Widgets);
  const edit = useDeltaValue(widgets.editing);
  const shell = useRef<HTMLDivElement>(null);
  const [preview, setPreview] = useState<Snap | null>(null);

  const phone = mode === 'compact';
  const here = order.filter((id) => windows[id]?.space === space);
  const open = phone ? here : here.filter((id) => !windows[id]?.minimised);
  const front = open.at(-1);
  const atHome = phone && (home || !front || !!windows[front]?.minimised);
  // Finger-sized bars and window buttons, also on a tablet wide enough for the desktop layout.
  const large = mode === 'medium' || (mode === 'expanded' && touch);
  // Two panes only when both stay usable. Otherwise one app at a time.
  const panes = mode === 'medium' && size.width >= size.height && size.width >= 760 ? open.slice(-2) : open.slice(-1);

  const full = phone ? null : workArea(large ? 44 : Math.max(32, 2 * Number.parseFloat(getComputedStyle(document.documentElement).fontSize)), size, safe, prefs.dock);
  // Above the soft keyboard. Where windows are saved stays as it was, so they go back afterwards.
  const area = full && { ...full, height: Math.min(full.height, size.height - keyboard - GAP - full.y) };
  const grid = full ? desktopGrid(full, size) : phoneGrid;
  const editing = edit && (!phone || atHome);
  // An app came in front, so it is over, not just out of sight.
  useEffect(() => { if (edit && !editing) widgets.edit(false); }, [edit, editing]);
  const place = (id: AppId): { rect: Rect; free: Rect; state: 'shown' | 'away' | 'minimised' | 'elsewhere' | 'hidden' } => {
    const whole: Rect = { x: 0, y: 0, width: size.width, height: size.height - keyboard };
    if (!area) return { rect: whole, free: whole, state: id !== front ? 'hidden' : atHome ? 'away' : 'shown' };
    const { bounds, snap, minimised } = windows[id] ?? {};
    const away = windows[id]?.space !== space;
    const free = clamp(bounds ?? opening(id, full!), area);
    // All of it above the keyboard, not only its title bar.
    if (keyboard) free.y = Math.max(area.y, Math.min(free.y, area.y + area.height - free.height));
    if (mode === 'expanded') return { rect: snap ? slot(snap, area) : free, free, state: minimised ? 'minimised' : away ? 'elsewhere' : 'shown' };
    // Launch order decides the side, so focusing a pane does not swap the two.
    const side = ids.map((i) => i.split('#')[0] as AppId).filter((a) => panes.includes(a)).indexOf(id);
    const rect = panes.length < 2 || side < 0 ? area : slot(side ? 'right' : 'left', area);
    return { rect, free, state: minimised ? 'minimised' : away ? 'elsewhere' : side < 0 ? 'hidden' : 'shown' };
  };

  // The overview scales the windows themselves. A phone shows the apps of every workspace, the latest first.
  const overview = over === 'overview';
  const cards = new Map<AppId, Card>();
  if (overview) {
    const low = size.height < 480;
    const room: Rect = area
      ? { x: area.x + 20, y: area.y + STRIP, width: area.width - 40, height: area.height - STRIP - 8 }
      : { x: safe.left + 20, y: safe.top + (low ? 40 : 104), width: size.width - safe.left - safe.right - 40, height: size.height - safe.top - safe.bottom - (low ? 92 : 180) };
    const shown = area ? ids.map((i) => i.split('#')[0] as AppId).filter((id) => here.includes(id)) : [...order].reverse();
    spread(shown.map((id) => place(id).rect), room, 44, area ? 24 : 14).forEach((card, i) => cards.set(shown[i]!, card));
  }
  const index = (id: number | undefined) => spaces.findIndex((s) => s.id === id);

  // Shortcuts are extras: each has a button or a menu entry. They rest while anything else has the screen.
  useEffect(() => {
    if (!active) return;
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || !e.altKey || e.metaKey || e.isComposing || shell.current!.closest('[inert]')) return;
      const run = { Space: () => desk.show(desk.over.peek() === 'launcher' ? null : 'launcher'), Tab: () => desk.show(desk.over.peek() === 'overview' ? null : 'overview'), ArrowLeft: () => desk.step(-1), ArrowRight: () => desk.step(1) }[e.code];
      if (run) { e.preventDefault(); e.stopPropagation(); run(); }
    };
    // Before the focused window, which would also take the arrow as its own.
    addEventListener('keydown', onKey, true);
    return () => removeEventListener('keydown', onKey, true);
  }, [active]);

  /** Where the focus last was inside each app. */
  const last = useRef(new Map<string, HTMLElement>());
  const remember = (e: FocusEvent) => {
    const el = e.target as HTMLElement;
    const app = el.closest<HTMLElement>('.window')?.dataset.app;
    if (app && !el.matches('.window, .window-controls *')) last.current.set(app, el);
  };
  const find = (what: string) => shell.current!.querySelector<HTMLElement>(what);
  /** Back to where the person was in the front app, or to where it wants to start. Not on a phone, where that would raise the keyboard unasked. */
  const enter = (app: HTMLElement) => {
    const to = phone ? null : last.current.get(app.dataset.app!) ?? app.querySelector<HTMLElement>('[data-autofocus]');
    if (to && app.contains(to)) to.focus({ preventScroll: true });
    if (!app.contains(document.activeElement)) app.focus({ preventScroll: true });
  };

  // Keyboard focus follows the front app, and returns to the icon of the app that left the screen.
  const shown = atHome || overview ? undefined : front;
  const was = useRef({ phone, shown, overview });
  useEffect(() => {
    const from = was.current;
    was.current = { phone, shown, overview };
    if (overview || desk.over.peek() === 'launcher' || desk.over.peek() === 'drawer' || from.phone !== phone || (from.shown === shown && from.overview === overview)) return;
    const app = shown && find('.window[data-focused]');
    if (app) { if (!app.contains(document.activeElement)) enter(app); return; }
    const to = find(from.overview ? "[data-tool='overview']" : `:is(.home, .dock) [data-app='${from.shown}']`) ?? find("[data-tool='launcher']");
    if (to && !to.contains(document.activeElement)) to.focus({ preventScroll: true });
  }, [phone, shown, overview]);
  // After logging in, unlocking or closing the launcher the focus is nowhere.
  useEffect(() => {
    if (!active || over || document.activeElement !== document.body) return;
    const app = shown && find('.window[data-focused]');
    if (app) enter(app); else focusHome(find("[data-tool='launcher']"));
  }, [active, over]);

  // An app that fills a phone also fills the strip around it that belongs to the real device.
  const fills = active && phone && !atHome && !overview ? front : undefined;
  useEffect(() => {
    const body = fills && !framed && find('.window[data-focused] .window-body');
    paintEdge('app', body ? getComputedStyle(body).backgroundColor : undefined);
    return () => paintEdge('app', undefined);
  }, [fills, scheme, size.width, framed]);

  // The desktop comes to rest while the lock screen is lifted off it.
  useLayoutEffect(() => {
    const el = shell.current!;
    if (!active) return;
    play(el, [{ scale: 1.09 }, { scale: 1 }], 760);
    el.querySelectorAll('.home-apps button, .widget, .dock').forEach((part, i) => play(part, [{ scale: .8, opacity: 0 }, { scale: 1, opacity: 1 }], Math.min(900, 520 + i * 45)));
  }, [active]);

  return (
    <div className="shell" ref={shell} onFocusCapture={remember} inert={!active} data-overview={overview || undefined} data-large={large || undefined} data-editing={editing || undefined}>
      {prefs.wallpaper === 'dawn' && <Wallpaper scheme={scheme} />}
      {area ? <Canvas area={full!} grid={grid} editing={editing} /> : <Home covered={!atHome || overview} under={over === 'launcher' || over === 'drawer'} editing={editing} drawer={prefs.apps === 'drawer'} />}
      <main className="workspace" inert={editing || overview}>
        {preview && area && <SnapPreview rect={slot(preview, area)} />}
        {ids.map((instance) => {
          const id = instance.split('#')[0] as AppId;
          if (!order.includes(id)) return null;
          const app = catalog[id];
          const { rect, state, free } = place(id);
          const snap = mode === 'expanded' ? windows[id]?.snap : undefined;
          return (
            <WindowFrame
              key={instance} app={id} title={app.name} mode={mode} focused={id === front && !overview} order={order.indexOf(id) + 1}
              items={() => [
                ...(mode === 'compact' ? [{ label: 'Home', run: desk.goHome }] : [{ label: 'Minimise', run: () => desk.minimise(id) }]),
                ...(mode === 'expanded' ? [{ label: windows[id]?.snap === 'full' ? 'Restore' : 'Maximise', run: () => desk.toggleMaximised(id) }] : []),
                ...(phone ? [] : apps.moves(id)), 'separator', apps.close(id),
              ]}
              side={Math.sign(index(windows[id]?.space) - index(space))} card={cards.get(id)}
              rect={rect} state={state} floating={free} snap={snap} area={mode === 'expanded' ? area : null} screen={`${mode} ${size.width} ${size.height}`}
              onPlace={(to) => desk.place(id, to)} onPreview={setPreview}
              onFocus={() => { if (desk.order.peek().at(-1) !== id) desk.open(id); }}
              onMinimise={() => desk.minimise(id)} onMaximise={() => desk.toggleMaximised(id)} onClose={() => session.close(id)}
            >
              <InjectionProvider injector={runtime.injector(instance)}><app.View /></InjectionProvider>
            </WindowFrame>
          );
        })}
      </main>
      {overview && <Overview cards={cards} phone={phone} size={size} rect={(id) => place(id).rect} dawn={prefs.wallpaper === 'dawn'} scheme={scheme} />}
      {phone ? (
        <>
          <Status phone home={atHome && !overview} scheme={scheme} />
          {prefs.navigation === 'buttons' ? <NavButtons atHome={atHome} /> : <HomeBar atHome={atHome} drawer={prefs.apps === 'drawer'} />}
        </>
      ) : (
        <>
          <MenuBar front={front} mode={mode} scheme={scheme} area={area!} free={front && place(front).free} />
          <Dock front={front} />
        </>
      )}
      {editing && <WidgetTray grid={grid} />}
      {(over === 'launcher' || over === 'drawer') && <Launcher key={over} drawer={over === 'drawer'} phone={phone} from={() => shell.current!.querySelector<HTMLElement>(`[data-tool='${over}']`)} />}
      {spaces.length > 1 && !phone && <p className="unseen" role="status">{spaces[index(space)]?.name}</p>}
    </div>
  );
}
