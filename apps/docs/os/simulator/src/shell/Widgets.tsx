import { useDeltaValue } from '@joinbud/delta-react';
import { useInject } from '@joinbud/react';
import { Bell, Check, Minus, MoreHorizontal, Plus } from 'lucide-react';
import { type CSSProperties, type MouseEvent, type PointerEvent, type ReactNode, useEffect, useRef, useState } from 'react';
import { catalog } from '../apps/catalog.tsx';
import { FilesState } from '../apps/files/Files.tsx';
import { arrange, type Cell, type Grid, put, step, type WidgetSize } from '../core/widgets.ts';
import type { Rect, Size } from '../core/wm.ts';
import { type FixtureNode, home } from '../platform/fixtures.ts';
import { Notices } from '../platform/notices.ts';
import { type Widget, type WidgetKind, Widgets, widgetSizes } from '../platform/widgets.ts';
import { Button, MenuButton, type MenuItem } from '../prism/components.tsx';
import { useContextMenu } from '../prism/context-menu.tsx';
import { AppIcon, FileArt } from '../prism/icons.tsx';
import { useLens } from '../prism/lens.ts';
import { Desk } from './desk.ts';
import { clock, time, useNow } from './Status.tsx';
import { stageOf, track } from '../prism/track.ts';

const UNIT = 160;
const GAP = 16;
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
      {...rest} ref={box} className="widget" aria-label={names[widget.kind]} data-kind={widget.kind} data-size={widget.size} data-held={held || undefined}
      style={{ '--x': cell.x, '--y': cell.y, '--w': cell.w, '--h': cell.h } as CSSProperties}
    >
      <div className="widget-face" inert={editing}><Face size={widget.size} /></div>
      {children}
    </section>
  );
}

export function WidgetGrid({ grid, editing, style }: { grid: Grid; editing: boolean; style?: CSSProperties }) {
  const widgets = useInject(Widgets);
  const list = useDeltaValue(widgets.list);
  const box = useRef<HTMLDivElement>(null);
  const [held, setHeld] = useState<{ id: number; from: Cell } | null>(null);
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

  const reorder = (id: number, to: number): Widget[] => {
    const rest = widgets.list.peek().filter((w) => w.id !== id);
    return rest.toSpliced(to, 0, widgets.list.peek().find((w) => w.id === id)!);
  };
  const drag = ({ id, size }: Widget, from: Cell) => (down: PointerEvent<HTMLElement>) => {
    if (!editing || down.button !== 0 || (down.target as Element).closest('button')) return;
    const el = down.currentTarget;
    const { scale } = stageOf(el);
    const pitch = (el.offsetWidth + GAP) / from.w;
    const page = el.closest('.home');
    const scrolled = page?.scrollTop ?? 0;
    const before = widgets.list.peek();
    let next: Widget[] | null = null;
    let moved = false;
    let over: number | undefined;
    const lift = () => { moved = true; setHeld({ id, from }); };
    const start = () => track(down.nativeEvent, (e) => {
      const [dx, dy] = [(e.clientX - down.clientX) / scale, (e.clientY - down.clientY) / scale + (page?.scrollTop ?? 0) - scrolled];
      if (!moved && Math.hypot(dx, dy) < 5) return;
      if (!moved) lift();
      el.style.setProperty('--dx', `${dx}px`);
      el.style.setProperty('--dy', `${dy}px`);
      const at = { x: from.x + dx / pitch, y: from.y + dy / pitch };
      if (grid.free) {
        next = put(before, id, { x: Math.round(at.x), y: Math.round(at.y) }, size, grid);
        setLanding(next && arrange(next, grid).get(id)!);
        return;
      }
      // On a phone the others make way while you drag.
      const [cx, cy] = [at.x + from.w / 2, at.y + from.h / 2];
      const now = widgets.list.peek();
      const under = [...arrange(now, grid)].find(([other, c]) => other !== id && cx >= c.x && cx < c.x + c.w && cy >= c.y && cy < c.y + c.h)?.[0];
      if (under !== undefined && under !== over) widgets.set(reorder(id, now.findIndex((w) => w.id === under)));
      over = under;
    }, (_, cancelled) => {
      el.style.removeProperty('--dx');
      el.style.removeProperty('--dy');
      carrying.current = false;
      setHeld(null);
      setLanding(null);
      if (cancelled) widgets.set(before);
      else if (next) widgets.set(next);
    });
    if (grid.free || down.pointerType !== 'touch') { start(); return; }
    // On a phone a swipe scrolls. Holding still for a moment picks the widget up.
    const waiting = new AbortController();
    const timer = setTimeout(() => { waiting.abort(); if (el.isConnected) { carrying.current = true; lift(); start(); } }, 220);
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
    const move = (label: string, next: Widget[] | null): MenuItem => ({ label, disabled: !next, run: () => { widgets.set(next!); widgets.say(`${name} moved ${label.slice(5)}.`); } });
    return [
      ...widgetSizes[kind].map((to): MenuItem => {
        const next = grid.free ? put(list, id, cell, to, grid) : list.map((w) => (w.id === id ? { ...w, size: to } : w));
        return { label: { small: 'Small', medium: 'Medium', large: 'Large' }[to], icon: to === size ? <Check size={15} /> : null, checked: to === size, disabled: !next, run: () => { widgets.set(next!); widgets.say(`${name} is now ${to}.`); } };
      }),
      'separator',
      ...(grid.free
        ? [move('Move left', step(list, id, -1, 0, grid)), move('Move right', step(list, id, 1, 0, grid)), move('Move up', step(list, id, 0, -1, grid)), move('Move down', step(list, id, 0, 1, grid))]
        : [move('Move earlier', index ? reorder(id, index - 1) : null), move('Move later', index < list.length - 1 ? reorder(id, index + 1) : null)]),
    ];
  };
  const remove = ({ id, kind }: Widget) => {
    widgets.remove(id);
    widgets.say(`${names[kind]} removed.`);
    // The button that had the focus is gone. The next one, or Done.
    requestAnimationFrame(() => (box.current?.querySelector<HTMLElement>('.widget-remove') ?? document.querySelector<HTMLElement>('.widget-tray .primary'))?.focus());
  };

  const rows = Math.max(0, ...[...cells.values()].map((c) => c.y + c.h));
  return (
    <div className="widgets" ref={box} style={{ '--cols': grid.cols, '--rows': grid.free ? grid.rows : rows, ...style } as CSSProperties}>
      {landing && <div className="widget-landing" style={{ '--x': landing.x, '--y': landing.y, '--w': landing.w, '--h': landing.h } as CSSProperties} />}
      {list.map((widget) => {
        const cell = cells.get(widget.id);
        if (!cell) return null;
        const mine = held?.id === widget.id;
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
    document.querySelector('.home .widget')?.scrollIntoView({ block: 'start' });
    // Escape first closes an open menu or puts back a dragged widget. Both are still there in the capture phase.
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape' && !document.querySelector('.menu, .dialog, .panel:not(.widget-tray), .widget[data-held]')) widgets.edit(false); };
    addEventListener('keydown', onKey, true);
    return () => {
      removeEventListener('keydown', onKey, true);
      // Back to where editing starts, unless an app has the focus now.
      requestAnimationFrame(() => { if (document.activeElement === document.body) document.querySelector<HTMLElement>('.home-edit[data-tool=widgets], .bar-item.mark')?.focus({ preventScroll: true }); });
    };
  }, []);
  const add = (kind: WidgetKind) => {
    const next = widgets.with(kind);
    if (!arrange(next, grid).has(next.at(-1)!.id)) { widgets.say(`No room for ${names[kind]}. Remove a widget or make one smaller.`); return; }
    widgets.set(next);
    widgets.say(`${names[kind]} added.`);
    requestAnimationFrame(() => [...document.querySelectorAll('.home .widget')].at(-1)?.scrollIntoView({ block: 'nearest' }));
  };
  return (
    <section className="panel widget-tray" ref={box} aria-label="Edit widgets">
      <header><h2>Widgets</h2><p role="status"><span key={said.n}>{said.text || (list.length ? `${grid.free ? 'Drag' : 'Hold and drag'} to move. Press one below to add it.` : 'Press one below to add it.')}</span></p><Button variant="primary" onClick={() => widgets.edit(false)}>Done</Button></header>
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
