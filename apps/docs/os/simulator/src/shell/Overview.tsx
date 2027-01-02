import { useDeltaValue } from '@joinbud/delta-react';
import { useInject } from '@joinbud/react';
import { Ellipsis, Plus, X } from 'lucide-react';
import { type CSSProperties, type PointerEvent, useEffect, useRef, useState } from 'react';
import { type AppId, catalog } from '../apps/catalog.tsx';
import { MAX_NAME, MAX_SPACES, neighbour, type Space } from '../core/spaces.ts';
import type { Card, Rect, Size } from '../core/wm.ts';
import { Spaces } from '../platform/spaces.ts';
import { Button, Dialog, IconButton, MenuButton, type MenuItem } from '../prism/components.tsx';
import { useContextMenu } from '../prism/context-menu.tsx';
import { AppIcon } from '../prism/icons.tsx';
import { Wallpaper } from '../prism/Wallpaper.tsx';
import { useAppMenu } from './app-menu.tsx';
import { Desk } from './desk.ts';
import { Session } from './session.ts';
import { ago, useNow } from './Status.tsx';
import { stageOf, swallowClick, track } from '../prism/track.ts';

/** Height of the row of workspaces above the cards, and the picture of one of them. */
export const STRIP = 168;
const TILE = 104;

/** A workspace in small: the wallpaper and where its windows are. */
function Tile({ space, here, size, apps, rect, dawn, scheme, onRemove }: {
  space: Space; here: boolean; size: Size; apps: readonly AppId[]; rect: (id: AppId) => Rect; dawn: boolean; scheme: 'light' | 'dark'; onRemove: () => void;
}) {
  const desk = useInject(Desk);
  const spaces = useInject(Spaces);
  const all = useDeltaValue(spaces.list);
  const [name, setName] = useState<string | null>(null);
  const [problem, setProblem] = useState<string>();
  const row = useRef<HTMLDivElement>(null);
  /** Removing the field can also send a blur, which must not save what Escape threw away. */
  const closed = useRef(false);
  const edit = () => { closed.current = false; setName(space.name); };
  const finish = (save: boolean, leaving = false) => {
    if (closed.current) return;
    const why = save && name !== null ? spaces.rename(space.id, name) : undefined;
    if (why && !leaving) { setProblem(why); return; }
    closed.current = true;
    setProblem(undefined);
    setName(null);
    requestAnimationFrame(() => { if (document.activeElement === document.body) row.current?.querySelector('button')?.focus(); });
  };
  const menu = useContextMenu();
  const at = all.indexOf(space);
  const items: MenuItem[] = [
    { label: 'Rename', run: () => setTimeout(edit) }, // after the menu has given the focus back
    { label: 'Move left', disabled: at === 0, run: () => spaces.shift(space.id, -1) },
    { label: 'Move right', disabled: at === all.length - 1, run: () => spaces.shift(space.id, 1) },
    'separator',
    { label: 'Remove', danger: true, disabled: all.length === 1, run: onRemove },
  ];
  const k = TILE / size.height;
  return (
    <li className="space" onContextMenu={menu(space.name, () => items)} data-space={space.id} style={{ width: Math.max(136, size.width * k) }}>
      <button type="button" className="space-open" aria-label={`${space.name}, ${apps.length === 1 ? '1 app' : `${apps.length} apps`}`} aria-current={here || undefined} onClick={() => { desk.go(space.id); desk.show(null); }}>
        {dawn && <Wallpaper scheme={scheme} />}
        {apps.map((id) => {
          const r = rect(id);
          return <i key={id} style={{ left: `${(r.x / size.width) * 100}%`, top: `${(r.y / size.height) * 100}%`, width: `${(r.width / size.width) * 100}%`, height: `${(r.height / size.height) * 100}%` }}><AppIcon id={id} size={20} /></i>;
        })}
      </button>
      <div className="space-name" ref={row}>
        {name === null ? (
          <><span onDoubleClick={edit}>{space.name}</span><MenuButton label={`${space.name} options`} className="icon-button" items={items}><Ellipsis size={16} /></MenuButton></>
        ) : (
          <input
            autoFocus aria-label="Workspace name" maxLength={MAX_NAME} value={name} aria-invalid={problem ? true : undefined} onFocus={(e) => e.target.select()}
            onChange={(e) => { setName(e.target.value); setProblem(undefined); }} onBlur={() => finish(true, true)}
            onKeyDown={(e) => { if (e.key === 'Enter') finish(true); else if (e.key === 'Escape') finish(false); }}
          />
        )}
      </div>
      {problem && <p className="space-problem" role="alert">{problem}</p>}
    </li>
  );
}

/**
 * Every open app at once. The windows themselves, scaled down by WindowFrame, lie behind this layer, so they stay live and keep their state.
 * On a phone it shows the apps of all workspaces, most recent first.
 */
export function Overview({ cards, phone, size, rect, dawn, scheme }: {
  cards: ReadonlyMap<AppId, Card>; phone: boolean; size: Size; rect: (id: AppId) => Rect; dawn: boolean; scheme: 'light' | 'dark';
}) {
  const desk = useInject(Desk);
  const session = useInject(Session);
  const spaces = useInject(Spaces);
  const [all, here, windows, order] = [useDeltaValue(spaces.list), useDeltaValue(desk.space), useDeltaValue(desk.windows), useDeltaValue(desk.order)];
  const now = useNow();
  const box = useRef<HTMLElement>(null);
  const [removing, setRemoving] = useState<Space | null>(null);
  const on = (id: number) => order.filter((a) => windows[a]?.space === id);
  const front = order.at(-1);

  useEffect(() => {
    const first = box.current!.querySelector<HTMLElement>(`[data-app='${front}'] .card-open`) ?? box.current!.querySelector<HTMLElement>('.space-open, .overview-done');
    first?.focus({ preventScroll: true });
    const onKey = (e: globalThis.KeyboardEvent) => { if (e.key === 'Escape' && !(e.target as Element).matches('input') && !document.querySelector('.menu:not([data-ghost]), .dialog, .panel:not([data-ghost])')) desk.show(null); };
    // In the capture phase, while an open menu is still there.
    document.addEventListener('keydown', onKey, true);
    return () => document.removeEventListener('keydown', onKey, true);
  }, []);
  // The closed one took the focus with it.
  useEffect(() => { if (document.activeElement === document.body) box.current!.querySelector<HTMLElement>('.card-open, .overview-done, .space-open')?.focus({ preventScroll: true }); }, [cards.size, all.length]);
  // Only the strip scrolls. `scrollIntoView` would also scroll a page that shows this in a frame.
  useEffect(() => {
    const tile = box.current!.querySelector('.space-open[aria-current]')?.closest<HTMLElement>('.space');
    const strip = tile?.parentElement;
    if (!tile || !strip) return;
    const [a, b] = [tile.getBoundingClientRect(), strip.getBoundingClientRect()];
    const { scale } = stageOf(tile);
    strip.scrollLeft += (Math.min(0, a.left - b.left) + Math.max(0, a.right - b.right)) / scale;
  }, [here, all.length]);

  const remove = (space: Space) => { if (on(space.id).length) setRemoving(space); else desk.removeSpace(space.id, neighbour(all, space.id)!.id); };
  const menu = useContextMenu();
  const { moves, close } = useAppMenu();

  /** Carries a card, and the window behind it, to another workspace. */
  const drag = (id: AppId) => (down: PointerEvent<HTMLElement>) => {
    if (down.button !== 0 || phone) return;
    const card = down.currentTarget.closest<HTMLElement>('.card')!;
    const parts = [card, card.closest('.shell')!.querySelector<HTMLElement>(`.window[data-app='${id}']`)!];
    const { scale } = stageOf(card);
    let moved = false;
    let over: HTMLElement | null = null;
    const mark = (to: HTMLElement | null) => { if (to !== over) { over?.removeAttribute('data-over'); to?.setAttribute('data-over', ''); over = to; } };
    track(down.nativeEvent, (e) => {
      const [dx, dy] = [(e.clientX - down.clientX) / scale, (e.clientY - down.clientY) / scale];
      if (!moved && Math.hypot(dx, dy) < 6) return;
      moved = true;
      for (const el of parts) { el.dataset.carried = ''; el.style.setProperty('--dx', `${dx}px`); el.style.setProperty('--dy', `${dy}px`); }
      mark(document.elementsFromPoint(e.clientX, e.clientY).map((el) => el.closest<HTMLElement>('.space')).find(Boolean) ?? null);
    }, (_, cancelled) => {
      if (!moved) return;
      const to = over?.dataset.space;
      mark(null);
      for (const el of parts) { delete el.dataset.carried; el.style.removeProperty('--dx'); el.style.removeProperty('--dy'); }
      if (cancelled) return;
      swallowClick();
      if (to && Number(to) !== here) desk.move(id, Number(to));
    });
  };

  return (
    <section ref={box} className="overview" aria-label={phone ? 'Recent apps' : 'Overview'} data-phone={phone || undefined} onClick={(e) => { if (e.target === e.currentTarget) desk.show(null); }}>
      {phone ? <h2>Recent apps</h2> : (
        <ul className="spaces" aria-label="Workspaces" onWheel={(e) => { if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) e.currentTarget.scrollLeft += e.deltaY; }}>
          {all.map((space) => <Tile key={space.id} space={space} here={space.id === here} size={size} apps={on(space.id).filter((id) => !windows[id]?.minimised)} rect={rect} dawn={dawn} scheme={scheme} onRemove={() => remove(space)} />)}
          {all.length < MAX_SPACES && <li><button type="button" className="space-add" aria-label="New workspace" title="New workspace" onClick={() => spaces.add()}><Plus size={22} /></button></li>}
        </ul>
      )}
      {[...cards].map(([id, { x, y, width, height }]) => {
        const { name } = catalog[id];
        const { minimised, used, space } = windows[id] ?? {};
        const where = phone && all.length > 1 ? all.find((s) => s.id === space)?.name : undefined;
        return (
          <article key={id} className="card" data-app={id} onContextMenu={menu(name, () => [{ label: `Show ${name}`, run: () => desk.open(id) }, ...(phone ? [] : moves(id)), close(id)])} style={{ left: x, top: y, width, height } as CSSProperties}>
            <button type="button" className="card-open" aria-label={`Show ${name}`} onClick={() => desk.open(id)} onPointerDown={drag(id)} />
            <IconButton className="card-close" label={`Close ${name}`} onClick={() => session.close(id)}><X size={14} strokeWidth={2.4} /></IconButton>
            <footer>
              <AppIcon id={id} size={26} />
              <span><strong>{name}</strong><small>{[where, minimised ? 'Minimised' : desk.unsaved(id) ? 'Unsaved' : id === front ? 'In front' : used && ago(used, now)].filter(Boolean).join(', ')}</small></span>
              {!phone && all.length > 1 && <MenuButton label={`Move ${name}`} className="icon-button" items={moves(id)}><Ellipsis size={16} /></MenuButton>}
            </footer>
          </article>
        );
      })}
      {!cards.size && <p className="overview-none">{phone ? 'No apps are open' : 'No apps are open here'}</p>}
      {phone && <button type="button" className="home-edit overview-done" onClick={desk.goHome}>Home</button>}
      {removing && (
        <Dialog
          title={`Remove ${removing.name}?`} description={`${new Intl.ListFormat('en').format(on(removing.id).map((id) => catalog[id].name))} ${on(removing.id).length === 1 ? 'is' : 'are'} open there.`} onDismiss={() => setRemoving(null)}
          actions={(
            <>
              <Button onClick={() => setRemoving(null)}>Cancel</Button>
              <Button variant="primary" onClick={() => { desk.removeSpace(removing.id, neighbour(all, removing.id)!.id); setRemoving(null); }}>Move to {neighbour(all, removing.id)!.name}</Button>
            </>
          )}
        />
      )}
    </section>
  );
}
