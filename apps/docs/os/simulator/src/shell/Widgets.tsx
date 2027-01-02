import { useDeltaValue } from '@joinbud/delta-react';
import { useInject } from '@joinbud/react';
import { Bell, Check, Minus, MoreHorizontal, Plus } from 'lucide-react';
import { type CSSProperties, type MouseEvent, type PointerEvent, type ReactNode, useEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { catalog } from '../apps/catalog.tsx';
import { FilesState } from '../apps/files/Files.tsx';
import { arrange, type Cell, type Grid, pageOf, pagesOf, put, shift, step, type WidgetSize } from '../core/widgets.ts';
import type { Rect, Size } from '../core/wm.ts';
import { type FixtureNode, home } from '../platform/fixtures.ts';
import { Notices } from '../platform/notices.ts';
import { type Widget, type WidgetKind, Widgets, widgetSizes } from '../platform/widgets.ts';
import { Button, MenuButton, type MenuItem } from '../prism/components.tsx';
import { useContextMenu } from '../prism/context-menu.tsx';
import { AppIcon, FileArt } from '../prism/icons.tsx';
import { useLens } from '../prism/lens.ts';
import { moves, play } from '../prism/motion.ts';
import { Desk } from './desk.ts';
import { clock, time, useNow } from './Status.tsx';
import { stageOf, track } from '../prism/track.ts';

const UNIT = 160;
const GAP = 16;
/** More would be hard to find anything on. */
export const MAX_PAGES = 6;
export const phoneGrid: Grid = { cols: 2, rows: 40, free: false };
/** As many cells as fit, ending above where a dock can be, so the tray for editing never hides a whole row. */
export const desktopGrid = (area: Rect, screen: Size): Grid => ({ cols: Math.floor((area.width + GAP - 16) / (UNIT + GAP)), rows: Math.floor((Math.min(area.height, screen.height - 86 - area.y) + GAP - 16) / (UNIT + GAP)), free: true });

const names: Record<WidgetKind, string> = { clock: 'Clock', calendar: 'Calendar', files: 'Recent files', recent: 'Continue', notices: 'Notifications' };

/* What is inside each widget */

function Dial({ now }: { now: Date }) {
  const minutes = now.getMinutes();
  return (
    <svg className="dial" viewBox="0 0 100 100" aria-hidden="true">
      <circle className="dial-face" cx="50" cy="50" r="49" />
      {Array.from({ length: 60 }, (_, i) => <path key={i} className={i % 5 ? 'dial-minute' : 'dial-hour'} d={i % 5 ? 'M50 4.5v2.6' : 'M50 5v6.5'} transform={`rotate(${i * 6} 50 50)`} />)}
      <path className="dial-hand wide" d="M50 50V26" transform={`rotate(${(now.getHours() % 12) * 30 + minutes / 2} 50 50)`} />
      <path className="dial-hand" d="M50 50V12" transform={`rotate(${minutes * 6} 50 50)`} />
      <circle className="dial-pin" cx="50" cy="50" r="2.6" />
    </svg>
  );
}
function Clock({ size }: { size: WidgetSize }) {
  const now = useNow();
  return (
    <>
      {size === 'small' ? <span className="sr-only">{clock(now)}</span> : (
        <div className="widget-lead"><b>{now.toLocaleDateString([], { weekday: 'long' })}</b><strong>{time(now)}</strong><span>{now.toLocaleDateString([], { day: 'numeric', month: 'long' })}</span></div>
      )}
      <Dial now={now} />
    </>
  );
}

/** This month, with today marked. The week starts where the reader's language starts it. */
function Month({ now }: { now: Date }) {
  const locale = new Intl.Locale(navigator.language) as Intl.Locale & { getWeekInfo?: () => { firstDay: number } };
  const firstDay = locale.getWeekInfo?.().firstDay ?? 1;
  const day = (n: number) => new Date(now.getFullYear(), now.getMonth(), n);
  const blank = (day(1).getDay() - firstDay + 7) % 7;
  const days = new Date(now.getFullYear(), now.getMonth() + 1, 0).getDate();
  return (
    <div className="month" aria-hidden="true">
      {Array.from({ length: 7 }, (_, i) => <b key={i}>{day(1 - blank + i).toLocaleDateString([], { weekday: 'narrow' })}</b>)}
      {Array.from({ length: days }, (_, i) => <span key={i} style={i ? undefined : { gridColumnStart: blank + 1 }} data-today={i + 1 === now.getDate() || undefined}>{i + 1}</span>)}
    </div>
  );
}
function Calendar({ size }: { size: WidgetSize }) {
  const now = useNow();
  const month = now.toLocaleDateString([], { month: 'long' });
  return (
    <>
      <div className="widget-lead"><b>{now.toLocaleDateString([], { weekday: 'long' })}</b><strong>{now.getDate()}</strong><span>{month}</span></div>
      {size !== 'small' && <Month now={now} />}
    </>
  );
}

/** For now: the fixture tree never changes, so this is worked out once. Ask the filesystem once there is one. */
const newest = ((): { node: FixtureNode; folder: string[] }[] => {
  const walk = (node: FixtureNode, folder: string[]): { node: FixtureNode; folder: string[] }[] =>
    node.children!.flatMap((n) => (n.children ? walk(n, [...folder, n.name]) : [{ node: n, folder }]));
  return walk(home, []).sort((a, b) => b.node.modified.localeCompare(a.node.modified));
})();
function RecentFiles({ size }: { size: WidgetSize }) {
  const desk = useInject(Desk);
  const show = (name: string, folder: string[]) => {
    desk.open('files');
    const files = desk.injector('files')!.get(FilesState);
    files.go(folder);
    files.selected.set(name);
  };
  return (
    <>
      <h3>{names.files}</h3>
      <ul className="widget-rows">
        {newest.slice(0, size === 'large' ? 7 : 3).map(({ node, folder }) => (
          <li key={node.name + folder}><button type="button" onClick={() => show(node.name, folder)}>
            <FileArt folder={false} type={node.name.split('.').at(-1)} size={28} /><strong>{node.name}</strong><span>{folder.at(-1)}</span>
          </button></li>
        ))}
      </ul>
    </>
  );
}

/** The app used last, one press away. The whole card is the button. */
function Recent() {
  const desk = useInject(Desk);
  const last = useDeltaValue(desk.order).at(-1);
  if (!last) return <p className="widget-empty">The app you used last will be here.</p>;
  return <button type="button" className="widget-recent" onClick={() => desk.open(last)}><AppIcon id={last} size={54} /><span>{names.recent}</span><strong>{catalog[last].name}</strong></button>;
}

function Unread({ size }: { size: WidgetSize }) {
  const list = useDeltaValue(useInject(Notices).list);
  const unread = list.filter((n) => !n.read).length;
  return (
    <>
      <div className="widget-lead"><b><Bell size={17} /></b><strong>{unread}</strong><span>unread</span></div>
      {size !== 'small' && (list.length
        ? <ul className="widget-notes">{list.slice(0, 2).map((n) => <li key={n.id}><strong>{n.title}</strong><span>{n.body}</span></li>)}</ul>
        : <p className="widget-empty">Nothing new.</p>)}
    </>
  );
}

const faces: Record<WidgetKind, (props: { size: WidgetSize }) => ReactNode> = { clock: Clock, calendar: Calendar, files: RecentFiles, recent: Recent, notices: Unread };

/* The grid they sit on */

function Tile({ widget, cell, held, editing, children, ...rest }: { widget: Widget; cell: Cell; held: boolean; editing: boolean; children: ReactNode; onPointerDown: (e: PointerEvent<HTMLElement>) => void; onContextMenu: (e: MouseEvent) => void }) {
  const box = useRef<HTMLElement>(null);
  useLens(box, { bevel: 26, strength: 55 });
  const Face = faces[widget.kind];
  return (
    <section
      {...rest} ref={box} className="widget" data-widget={widget.id} aria-label={names[widget.kind]} data-kind={widget.kind} data-size={widget.size} data-held={held || undefined}
      style={{ '--x': cell.x, '--y': cell.y, '--w': cell.w, '--h': cell.h } as CSSProperties}
    >
      <div className="widget-face" inert={editing}><Face size={widget.size} /></div>
      {children}
    </section>
  );
}

/** Gives the focus to something on the home screen. On a page that is out of view nothing can have it, so there the page's dot gets it. */
export const focusHome = (to: HTMLElement | null | undefined) => (to?.closest('[inert]') ? document.querySelector<HTMLElement>('.home-dots [aria-current]') : to)?.focus({ preventScroll: true });

/** A widget that somebody has in hand, and the place it was taken from. */
export type Held = { id: number; from: Cell; page: number } | null;

/** On a phone there is one for each page. `hold` is what they share, for a widget can go from one to another. */
export function WidgetGrid({ grid, editing, style, page = 0, hold }: { grid: Grid; editing: boolean; style?: CSSProperties; page?: number; hold?: [Held, (next: Held) => void] }) {
  const widgets = useInject(Widgets);
  const everything = useDeltaValue(widgets.list);
  const list = grid.free ? everything : everything.filter((w) => pageOf(w) === page);
  const box = useRef<HTMLDivElement>(null);
  const own = useState<Held>(null);
  const [held, setHeld] = hold ?? own;
  const [landing, setLanding] = useState<Cell | null>(null);
  const cells = arrange(list, grid);
  const menu = useContextMenu();
  /** Once a finger has picked a widget up, its movement must not scroll the page as well. The browser only listens if this was here before the touch. */
  const carrying = useRef(false);
  useEffect(() => {
    if (!editing) return;
    const el = box.current!;
    const stay = (e: TouchEvent) => { if (carrying.current) e.preventDefault(); };
    el.addEventListener('touchmove', stay, { passive: false });
    return () => el.removeEventListener('touchmove', stay);
  }, [editing]);

  /** On a desktop it lands in the nearest gap. */
  const slide = ({ id, size }: Widget, from: Cell, down: PointerEvent<HTMLElement>, el: HTMLElement) => {
    const { scale } = stageOf(el);
    const pitch = (el.offsetWidth + GAP) / from.w;
    const before = widgets.list.peek();
    let next: Widget[] | null = null;
    let moved = false;
    track(down.nativeEvent, (e) => {
      const [dx, dy] = [(e.clientX - down.clientX) / scale, (e.clientY - down.clientY) / scale];
      if (!moved && Math.hypot(dx, dy) < 5) return;
      if (!moved) { moved = true; setHeld({ id, from, page }); }
      el.style.setProperty('--dx', `${dx}px`);
      el.style.setProperty('--dy', `${dy}px`);
      next = put(before, id, { x: Math.round(from.x + dx / pitch), y: Math.round(from.y + dy / pitch) }, size, grid);
      setLanding(next && arrange(next, grid).get(id)!);
    }, (_, cancelled) => {
      el.style.removeProperty('--dx');
      el.style.removeProperty('--dy');
      setHeld(null);
      setLanding(null);
      if (next && !cancelled) widgets.set(next);
    });
  };

  /**
   * On a phone the others make way while it is dragged, and at the edge of the screen the page turns.
   * A copy follows the finger above all pages. The widget itself waits where it was: a touch ends when the element it began on goes away.
   */
  const carry = ({ id }: Widget, from: Cell, down: PointerEvent<HTMLElement>, el: HTMLElement) => {
    const { scale, width, point } = stageOf(el);
    const home = el.closest<HTMLElement>('.home')!;
    const pages = home.querySelector<HTMLElement>('.home-pages')!;
    const before = widgets.list.peek();
    const size = [el.offsetWidth, el.offsetHeight] as const;
    const pitch = (size[0] + GAP) / from.w;
    const r = el.getBoundingClientRect();
    const at = point({ clientX: r.left, clientY: r.top });
    let copy: HTMLElement | undefined;
    let now = page;
    let over: number | undefined;
    let edge = 0;
    let timer = 0;
    const lift = () => {
      copy = el.cloneNode(true) as HTMLElement;
      copy.inert = true;
      copy.setAttribute('aria-hidden', 'true');
      copy.removeAttribute('data-widget');
      copy.dataset.held = '';
      Object.assign(copy.style, { left: `${at.x}px`, top: `${at.y}px`, width: `${size[0]}px`, height: `${size[1]}px` });
      home.append(copy);
      setHeld({ id, from, page });
    };
    const turn = () => {
      if (!widgets.editing.peek()) return;
      const to = now + edge;
      if (to < 0 || to >= Math.min(MAX_PAGES, pagesOf(before) + 1)) return; // one new page at most
      now = to;
      over = undefined;
      widgets.set(shift(widgets.list.peek(), id, { page: to }));
      pages.scrollTo({ left: to * pages.clientWidth, behavior: moves(el) ? 'smooth' : 'instant' });
      timer = window.setTimeout(turn, 900); // held there, it goes on
    };
    if (down.pointerType === 'touch') lift();
    track(down.nativeEvent, (e) => {
      // Editing ended under the finger. The widget stays where it last was.
      if (!widgets.editing.peek()) { clearTimeout(timer); if (copy) copy.hidden = true; return; }
      const [dx, dy] = [(e.clientX - down.clientX) / scale, (e.clientY - down.clientY) / scale];
      if (!copy && Math.hypot(dx, dy) < 5) return;
      if (!copy) lift();
      copy!.style.setProperty('--dx', `${dx}px`);
      copy!.style.setProperty('--dy', `${dy}px`);
      const x = point(e).x;
      const side = x < 26 ? -1 : x > width - 26 ? 1 : 0;
      if (side !== edge) { edge = side; clearTimeout(timer); if (side) timer = window.setTimeout(turn, 420); }
      const grids = pages.children[now]!.querySelector('.widgets')!.getBoundingClientRect();
      const c = copy!.getBoundingClientRect();
      const [cx, cy] = [(c.left + c.width / 2 - grids.left) / scale / pitch, (c.top + c.height / 2 - grids.top) / scale / pitch];
      const all = widgets.list.peek();
      const under = [...arrange(all.filter((w) => pageOf(w) === now), grid)].find(([other, t]) => other !== id && cx >= t.x && cx < t.x + t.w && cy >= t.y && cy < t.y + t.h)?.[0];
      if (under !== undefined && under !== over) widgets.set(shift(all, id, { before: under }));
      over = under;
    }, (_, cancelled) => {
      clearTimeout(timer);
      carrying.current = false;
      if (!copy) return;
      const last = copy.getBoundingClientRect();
      copy.remove();
      flushSync(() => { setHeld(null); if (cancelled) widgets.set(before); });
      if (cancelled) pages.scrollTo({ left: page * pages.clientWidth, behavior: 'instant' });
      const there = home.querySelector(`[data-widget='${id}']`);
      const to = there?.getBoundingClientRect();
      if (to) play(there!, [{ transform: `translate(${(last.left - to.left) / scale}px, ${(last.top - to.top) / scale}px) scale(1.04)` }, { transform: 'none' }], 320);
    });
  };
  const drag = (widget: Widget, from: Cell) => (down: PointerEvent<HTMLElement>) => {
    if (!editing || !down.isPrimary || down.button !== 0 || (down.target as Element).closest('button')) return;
    const el = down.currentTarget;
    const start = () => (grid.free ? slide : carry)(widget, from, down, el);
    if (grid.free || down.pointerType !== 'touch') { start(); return; }
    // On a phone a swipe scrolls. Holding still for a moment picks the widget up.
    const waiting = new AbortController();
    const timer = setTimeout(() => { waiting.abort(); if (el.isConnected) { carrying.current = true; start(); } }, 220);
    const give = () => { clearTimeout(timer); waiting.abort(); };
    const { signal } = waiting;
    addEventListener('pointermove', (e: globalThis.PointerEvent) => { if (Math.hypot(e.clientX - down.clientX, e.clientY - down.clientY) > 8) give(); }, { signal });
    addEventListener('pointerup', give, { signal });
    addEventListener('pointercancel', give, { signal });
    // A second finger. This same press is still on its way up to the window, and does not count.
    addEventListener('pointerdown', (e) => { if (e !== down.nativeEvent) give(); }, { signal });
  };

  /** Everything dragging can do, without dragging. */
  const options = ({ id, kind, size }: Widget, cell: Cell): MenuItem[] => {
    const index = list.findIndex((w) => w.id === id);
    const name = names[kind];
    const move = (label: string, next: Widget[] | null, along = false): MenuItem => ({ label, disabled: !next, run: () => {
      widgets.set(next!);
      widgets.say(`${name} moved ${label.slice(5)}.`);
      // Goes along with it. The page may only be there after the next drawing.
      if (along) requestAnimationFrame(() => { const pages = document.querySelector('.home-pages')!, to = pageOf(widgets.list.peek().find((w) => w.id === id)!); pages.scrollTo({ left: to * pages.clientWidth, behavior: moves(pages) ? 'smooth' : 'instant' }); });
    } });
    return [
      ...widgetSizes[kind].map((to): MenuItem => {
        const next = grid.free ? put(list, id, cell, to, grid) : everything.map((w) => (w.id === id ? { ...w, size: to } : w));
        return { label: { small: 'Small', medium: 'Medium', large: 'Large' }[to], icon: to === size ? <Check size={15} /> : null, checked: to === size, disabled: !next, run: () => { widgets.set(next!); widgets.say(`${name} is now ${to}.`); } };
      }),
      'separator',
      ...(grid.free
        ? [move('Move left', step(list, id, -1, 0, grid)), move('Move right', step(list, id, 1, 0, grid)), move('Move up', step(list, id, 0, -1, grid)), move('Move down', step(list, id, 0, 1, grid))]
        : [
          move('Move earlier', index ? shift(everything, id, { before: list[index - 1]!.id }) : null), move('Move later', index < list.length - 1 ? shift(everything, id, { before: list[index + 1]!.id }) : null),
          move('Move to the page before', page ? shift(everything, id, { page: page - 1 }) : null, true),
          // One that is alone on the last page would only leave it behind, empty.
          move('Move to the next page', page + 1 < Math.min(MAX_PAGES, pagesOf(everything) + (list.length > 1 || !page ? 1 : 0)) ? shift(everything, id, { page: page + 1 }) : null, true),
        ]),
    ];
  };
  const remove = ({ id, kind }: Widget) => {
    widgets.remove(id);
    widgets.say(`${names[kind]} removed.`);
    // The button that had the focus is gone. The next one, or Done.
    requestAnimationFrame(() => (box.current?.querySelector<HTMLElement>('.widget-remove') ?? document.querySelector<HTMLElement>('.widget-tray .primary'))?.focus());
  };

  const target = held && !grid.free ? cells.get(held.id) : landing;
  const rows = Math.max(0, ...[...cells.values()].map((c) => c.y + c.h));
  return (
    <div className="widgets" ref={box} style={{ '--cols': grid.cols, '--rows': grid.free ? grid.rows : rows, ...style } as CSSProperties}>
      {target && <div className="widget-landing" style={{ '--x': target.x, '--y': target.y, '--w': target.w, '--h': target.h } as CSSProperties} />}
      {/* The one in hand stays in the page it came from until it is let go. Where it will land is only an outline. */}
      {(held && held.page === page && !list.some((w) => w.id === held.id) ? [...list, everything.find((w) => w.id === held.id)!] : list).map((widget) => {
        const mine = held?.id === widget.id;
        const cell = cells.get(widget.id) ?? (mine ? held.from : undefined);
        if (!cell || (mine && held.page !== page)) return null;
        return (
          <Tile key={widget.id} widget={widget} cell={mine ? held.from : cell} held={mine} editing={editing} onPointerDown={drag(widget, cell)}
            onContextMenu={menu(names[widget.kind], () => [...options(widget, cell), 'separator', ...(editing ? [] : [{ label: 'Edit widgets', run: () => widgets.edit(true) }]), { label: `Remove ${names[widget.kind]}`, danger: true, run: () => remove(widget) }])}>
            {editing && (
              <>
                <button type="button" className="widget-remove" aria-label={`Remove ${names[widget.kind]}`} onClick={() => remove(widget)}><Minus size={15} strokeWidth={3} /></button>
                <MenuButton label={`${names[widget.kind]} options`} className="widget-options" items={() => options(widget, cell)}><MoreHorizontal size={17} /></MenuButton>
              </>
            )}
          </Tile>
        );
      })}
    </div>
  );
}

/** The desktop itself: widgets on the wallpaper, below every window. A right click offers what the Auris menu also has. */
export function Canvas({ area, grid, editing }: { area: Rect; grid: Grid; editing: boolean }) {
  const widgets = useInject(Widgets);
  const desk = useInject(Desk);
  const menu = useContextMenu();
  const openMenu = menu('Desktop', () => (editing ? [] : [
    { label: 'Edit widgets', run: () => widgets.edit(true) }, 'separator',
    { label: 'Apps', run: () => desk.show('launcher') }, { label: 'Overview', run: () => desk.show('overview') }, 'separator',
    { label: 'Settings', run: () => desk.open('settings') },
  ]));
  return (
    <div className="canvas" onContextMenu={openMenu}>
      <WidgetGrid grid={grid} editing={editing} style={{ left: area.x + area.width - 8 - (grid.cols * (UNIT + GAP) - GAP), top: area.y + 8 }} />
    </div>
  );
}

/** What can be added, drawn as it will look. */
export function WidgetTray({ grid }: { grid: Grid }) {
  const widgets = useInject(Widgets);
  const list = useDeltaValue(widgets.list);
  const box = useRef<HTMLElement>(null);
  const said = useDeltaValue(widgets.said);
  useLens(box, { bevel: 18, strength: 40 });
  useEffect(() => {
    box.current!.querySelector<HTMLElement>('.primary')!.focus({ preventScroll: true });
    // A phone shows what is being edited, not the clock and the apps.
    document.querySelector('.home-page[data-current] .widget')?.scrollIntoView({ block: 'start' });
    // Escape first closes an open menu or puts back a dragged widget. Both are still there in the capture phase.
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape' && !document.querySelector('.menu, .dialog, .panel:not(.widget-tray), .widget[data-held]')) widgets.edit(false); };
    addEventListener('keydown', onKey, true);
    return () => {
      removeEventListener('keydown', onKey, true);
      // Back to where editing starts, unless an app has the focus now.
      requestAnimationFrame(() => { if (document.activeElement === document.body) focusHome(document.querySelector<HTMLElement>('.home-edit[data-tool=widgets], .bar-item.mark')); });
    };
  }, []);
  const add = (kind: WidgetKind) => {
    const next = widgets.with(kind, grid.free ? 0 : widgets.page.peek());
    if (!arrange(next, grid).has(next.at(-1)!.id)) { widgets.say(`No room for ${names[kind]}. Remove a widget or make one smaller.`); return; }
    widgets.set(next);
    widgets.say(`${names[kind]} added.`);
    requestAnimationFrame(() => document.querySelector(`.home [data-widget='${next.at(-1)!.id}']`)?.scrollIntoView({ block: 'nearest' }));
  };
  return (
    <section className="panel widget-tray" ref={box} aria-label="Edit widgets">
      <header><h2>Widgets</h2><p role="status"><span key={said.n}>{said.text || (list.length ? grid.free ? 'Drag to move. Press one below to add it.' : 'Hold and drag to move. At the edge, the page turns.' : 'Press one below to add it.')}</span></p><Button variant="primary" onClick={() => widgets.edit(false)}>Done</Button></header>
      <div className="widget-samples">
        {(Object.keys(widgetSizes) as WidgetKind[]).map((kind) => {
          const Face = faces[kind];
          const size = widgetSizes[kind][0];
          return (
            <button key={kind} type="button" aria-label={`Add ${names[kind]}`} onClick={() => add(kind)}>
              <span className="widget-sample" data-kind={kind} data-size={size} aria-hidden="true" inert><span className="widget-face"><Face size={size} /></span></span>
              <span><i><Plus size={12} strokeWidth={3} /></i>{names[kind]}</span>
            </button>
          );
        })}
      </div>
    </section>
  );
}
