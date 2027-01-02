import { useDeltaValue } from '@joinbud/delta-react';
import { useInject } from '@joinbud/react';
import { ChevronLeft, ChevronUp, House, Search, Square } from 'lucide-react';
import { type PointerEvent, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { type AppId, catalog } from '../apps/catalog.tsx';
import { Widgets } from '../platform/widgets.ts';
import { useContextMenu } from '../prism/context-menu.tsx';
import { AppIcon } from '../prism/icons.tsx';
import { leave, moves } from '../prism/motion.ts';
import { stageOf, swallowClick, track } from '../prism/track.ts';
import { useAppMenu } from './app-menu.tsx';
import { Desk } from './desk.ts';
import { time, useNow } from './Status.tsx';
import { pagesOf } from '../core/widgets.ts';
import { type Held, MAX_PAGES, phoneGrid, WidgetGrid } from './Widgets.tsx';

/** What a pull on a page of the home screen would open. Further up or down it still scrolls. */
const pulls = (at: EventTarget, dx: number, dy: number, drawer: boolean) => {
  const from = at as Element;
  const el = from.closest('.home-page') ?? from.closest('.home-foot')?.parentElement!.querySelector('.home-page[data-current]');
  if (!el || Math.abs(dy) <= Math.abs(dx)) return null;
  if (dy > 0) return el.scrollTop <= 0 ? 'launcher' : null;
  return drawer && el.scrollTop + el.clientHeight >= el.scrollHeight - 1 ? 'drawer' : null;
};

/**
 * The phone's home screen, with every app on it or with a button for the drawer that has them.
 * Pull it down to search, and up for the drawer. Both are also buttons. Widgets can go on more pages beside the first.
 */
export function Home({ covered, under, editing, drawer }: { covered: boolean; /** The search or the drawer is open over it. */ under: boolean; editing: boolean; drawer: boolean }) {
  const desk = useInject(Desk);
  const widgets = useInject(Widgets);
  const now = useNow();
  const order = useDeltaValue(desk.order);
  const menu = useContextMenu();
  const apps = useAppMenu();
  const box = useRef<HTMLDivElement>(null);
  const pages = useRef<HTMLDivElement>(null);
  const page = useDeltaValue(widgets.page);
  const hold = useState<Held>(null);
  const used = pagesOf(useDeltaValue(widgets.list));
  // While editing there is one more, to put something on.
  const count = editing ? Math.min(MAX_PAGES, used + 1) : used;
  const turn = (to: number) => pages.current!.scrollTo({ left: to * pages.current!.clientWidth, behavior: moves(pages.current!) ? 'smooth' : 'instant' });
  /** The screen may be gone by the time its size is reported. */
  const stay = (to: number) => pages.current?.scrollTo({ left: to * pages.current.clientWidth, behavior: 'instant' });
  // Editing scrolls to the widgets. Afterwards the clock is back.
  useEffect(() => { if (!editing) for (const p of pages.current!.children) p.scrollTop = 0; }, [editing]);
  // Pages that are gone move the others along. Before the browser reports the place it was left in.
  const before = useRef(count);
  useLayoutEffect(() => {
    if (count < before.current) { const to = Math.min(widgets.page.peek(), count - 1); widgets.turn(to); stay(to); }
    before.current = count;
  }, [count]);
  // A phone that was turned leaves it between two.
  useEffect(() => {
    const size = new ResizeObserver(() => stay(widgets.page.peek()));
    size.observe(pages.current!);
    return () => size.disconnect();
  }, []);

  // The browser would scroll with the same finger. Only a listener that is not passive can stop it, and only at the first move.
  useEffect(() => {
    const el = box.current!;
    let from: Touch | undefined;
    let ours: boolean | undefined;
    const start = (e: TouchEvent) => { from = e.touches.length === 1 ? e.touches[0] : undefined; ours = undefined; };
    const move = (e: TouchEvent) => {
      const at = e.touches[0]!;
      if (!from || editing) return;
      ours ??= !!pulls(e.target!, at.clientX - from.clientX, at.clientY - from.clientY, drawer);
      if (ours && e.cancelable) e.preventDefault();
    };
    el.addEventListener('touchstart', start, { passive: true });
    el.addEventListener('touchmove', move, { passive: false });
    return () => { el.removeEventListener('touchstart', start); el.removeEventListener('touchmove', move); };
  }, [editing, drawer]);

  const onPointerDown = (down: PointerEvent<HTMLDivElement>) => {
    if (editing || down.button !== 0) return;
    const el = down.currentTarget;
    const { scale } = stageOf(el);
    const row = pages.current!;
    const from = row.scrollLeft;
    let to: ReturnType<typeof pulls> | 'page' | undefined;
    let far = 0;
    track(down.nativeEvent, (e) => {
      const [dx, dy] = [(e.clientX - down.clientX) / scale, (e.clientY - down.clientY) / scale];
      if (to === undefined && Math.hypot(dx, dy) < 8) return;
      // A finger scrolls the pages by itself. A mouse, which stands in for one on the website, has to be followed.
      if (to === undefined) to = count > 1 && down.pointerType === 'mouse' && Math.abs(dx) > Math.abs(dy) ? 'page' : pulls(down.target, dx, dy, drawer);
      if (to === 'page') { far = dx; row.style.scrollSnapType = 'none'; row.scrollLeft = from - dx; return; }
      if (!to) return;
      const way = to === 'launcher' ? 1 : -1;
      far = Math.max(0, dy * way);
      el.dataset.pulled = '';
      el.style.setProperty('--pulled', String((way * far) / (far + 120))); // the further, the heavier
    }, (e, cancelled) => {
      if (!to) return;
      if (to === 'page') {
        swallowClick();
        const next = Math.round(from / row.clientWidth) - (!cancelled && Math.abs(far) > 50 ? Math.sign(far) : 0);
        turn(Math.max(0, Math.min(count - 1, next)));
        // Snapping would cut the way there short.
        setTimeout(() => { row.style.scrollSnapType = ''; }, 420);
        return;
      }
      delete el.dataset.pulled;
      el.style.removeProperty('--pulled');
      swallowClick();
      const quick = far / Math.max(1, e.timeStamp - down.timeStamp) > 0.4;
      // At once, while the browser still takes it for the finger's doing: only then may a phone raise its keyboard.
      if (!cancelled && (far > 64 || (quick && far > 22))) flushSync(() => desk.show(to as 'launcher' | 'drawer'));
    });
  };

  return (
    <div
      ref={box} onPointerDown={onPointerDown}
      onContextMenu={menu('Home screen', () => (editing ? [] : [{ label: 'Edit widgets', run: () => widgets.edit(true) }, { label: 'Search apps', run: () => desk.show('launcher') }, ...(drawer ? [{ label: 'All apps', run: () => desk.show('drawer') }] : []), 'separator', { label: 'Settings', run: () => desk.open('settings') }]))}
      className="home" inert={covered} data-covered={covered || undefined} data-under={under || undefined}>
      <div className="home-pages" ref={pages} onScroll={(e) => { const el = e.currentTarget; if (e.target === el) widgets.turn(Math.max(0, Math.min(count - 1, Math.round(el.scrollLeft / el.clientWidth)))); }}>
        {Array.from({ length: count }, (_, n) => (
          <div key={n} className="home-page" data-current={n === page || undefined} inert={n !== page && !hold[0]} {...(count > 1 && { role: 'group', 'aria-label': `Page ${n + 1} of ${count}` })}>
            {n === 0 && (
              <header className="home-clock">
                <span>{now.toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'long' })}</span>
                <strong>{time(now)}</strong>
              </header>
            )}
            {n === 0 && !drawer && (
              <nav className="home-apps" aria-label="Apps" inert={editing}>
                {(Object.keys(catalog) as AppId[]).map((id) => (
                  <button key={id} type="button" data-app={id} onContextMenu={menu(catalog[id].name, () => apps.icon(id, false))} onClick={() => desk.open(id)}><AppIcon id={id} size={58} /><span>{catalog[id].name}</span></button>
                ))}
              </nav>
            )}
            <WidgetGrid grid={phoneGrid} editing={editing} page={n} hold={hold} />
            {editing && n === used && <p className="home-here">Drag a widget here, or press one below to add it.</p>}
            {n === 0 && !editing && (
              <div className="home-tools">
                <button type="button" className="home-edit" data-tool="launcher" onClick={() => desk.show('launcher')}><Search size={14} strokeWidth={2.4} />Search</button>
                {order.length > 0 && <button type="button" className="home-edit" data-tool="overview" onClick={() => desk.show('overview')}>Recent apps</button>}
                <button type="button" className="home-edit" data-tool="widgets" onClick={() => widgets.edit(true)}>Edit widgets</button>
              </div>
            )}
          </div>
        ))}
      </div>
      <div className="home-foot">
        {count > 1 && <nav className="home-dots" aria-label="Pages">{Array.from({ length: count }, (_, n) => <button key={n} type="button" aria-label={`Page ${n + 1}`} aria-current={n === page || undefined} onClick={() => turn(n)}><i /></button>)}</nav>}
        {drawer && !editing && <button type="button" className="home-drawer" data-tool="drawer" aria-haspopup="dialog" onClick={() => desk.show('drawer')}><ChevronUp size={18} strokeWidth={2.4} />All apps</button>}
      </div>
    </div>
  );
}

/** Goes home. From there it goes on to the first page, unless the press only closed something. */
function useGoHome(atHome: boolean) {
  const desk = useInject(Desk);
  const widgets = useInject(Widgets);
  return () => {
    const open = !!desk.over.peek() || widgets.editing.peek();
    const closed = dismiss();
    widgets.edit(false);
    desk.goHome();
    if (!atHome || open || closed) return;
    const pages = document.querySelector('.home-pages')!;
    const behavior = moves(pages) ? 'smooth' : 'instant';
    pages.scrollTo({ left: 0, behavior });
    pages.firstElementChild!.scrollTo({ top: 0, behavior });
  };
}

/**
 * The strip at the bottom edge, on every screen of the phone: swipe up to go home, up and hold for recent apps, sideways to change app.
 * The bar itself is also a button, because a gesture must never be the only way out.
 */
export function HomeBar({ atHome, drawer }: { atHome: boolean; drawer: boolean }) {
  const desk = useInject(Desk);
  const widgets = useInject(Widgets);
  const goHome = useGoHome(atHome);
  const onPointerDown = (down: PointerEvent<HTMLElement>) => {
    const over = desk.over.peek() === 'overview';
    const el = down.currentTarget.closest('.shell')!.querySelector<HTMLElement>(over ? '.overview' : atHome ? '.home' : '.window[data-focused][data-state=shown]');
    if (down.button !== 0 || !el) return;
    const { scale, height } = stageOf(el);
    const offset = (e: { clientX: number; clientY: number }) => ({ dx: (e.clientX - down.clientX) / scale, up: Math.max(0, down.clientY - e.clientY) / scale });
    let moved = false;
    /** When and where the finger last really moved, to tell a hold from a swipe. */
    let still = { x: down.clientX, y: down.clientY, at: down.timeStamp };
    track(down.nativeEvent, (e) => {
      const { dx, up } = offset(e);
      if (!moved && Math.hypot(dx, up) < 8) return;
      moved = true;
      if (Math.hypot(e.clientX - still.x, e.clientY - still.y) > 6) still = { x: e.clientX, y: e.clientY, at: e.timeStamp };
      el.dataset.held = '';
      el.style.setProperty('--lift', String(Math.min(1, up / (height * 0.6))));
      el.style.setProperty('--slide', `${dx}px`);
    }, (e, cancelled) => {
      if (!moved) return;
      delete el.dataset.held;
      el.style.removeProperty('--lift');
      el.style.removeProperty('--slide');
      if (cancelled) return;
      swallowClick();
      const { dx, up } = offset(e);
      const quick = up / Math.max(1, e.timeStamp - down.timeStamp) > 0.35;
      const all = desk.order.peek();
      if (up > 90 && !over && e.timeStamp - still.at > 350) desk.show('overview');
      else if (up > 90 || (quick && up > 24)) { if (atHome && drawer && !desk.over.peek() && !widgets.editing.peek()) desk.show('drawer'); else goHome(); }
      else if (over || Math.abs(dx) <= 70) return;
      // From the home screen, the last app is beside it.
      else if (atHome) { if (all.length) desk.open(all.at(-1)!); }
      else if (all.length > 1) {
        const shell = el.closest<HTMLElement>('.shell')!;
        leave(el, [{ translate: `${dx}px 0` }, { translate: `${Math.sign(dx) * 100}% 0` }], 240);
        shell.dataset.enter = dx > 0 ? 'left' : 'right';
        setTimeout(() => delete shell.dataset.enter, 400);
        desk.open(dx > 0 ? all.at(-2)! : all[0]!);
      }
    });
  };
  // Like the buttons below, it leaves the focus where it is.
  return <div className="home-bar" data-home={atHome || undefined} onMouseDown={(e) => e.preventDefault()} onPointerDown={onPointerDown}><button type="button" aria-label="Home" onClick={goHome}><i /></button></div>;
}

/** Closes the menu or the panel that is in front, as Escape does. */
function dismiss() {
  if (!document.querySelector('.stage :is(.menu, .panel:not(.widget-tray)):not([data-ghost])')) return false;
  (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
  return true;
}

/** The other way to get around a phone: back, home and recent apps as buttons. */
export function NavButtons({ atHome }: { atHome: boolean }) {
  const desk = useInject(Desk);
  const goHome = useGoHome(atHome);
  const back = () => {
    if (dismiss()) return;
    if (desk.over.peek()) return desk.show(null);
    // An app marks its own way back. Without one, or at its beginning, there is only home.
    const own = atHome ? null : document.querySelector<HTMLButtonElement>('.window[data-focused] [data-back]:not(:disabled)');
    if (own) own.click(); else goHome();
  };
  return (
    // A press must not take the focus from what is open, which would close it before its turn.
    <nav className="nav-buttons" aria-label="System" data-home={atHome || undefined} onMouseDown={(e) => e.preventDefault()}>
      <button type="button" aria-label="Back" onClick={back}><ChevronLeft size={23} /></button>
      <button type="button" aria-label="Home" onClick={goHome}><House size={20} /></button>
      <button type="button" aria-label="Recent apps" onClick={() => { dismiss(); desk.show(desk.over.peek() === 'overview' ? null : 'overview'); }}><Square size={18} /></button>
    </nav>
  );
}
