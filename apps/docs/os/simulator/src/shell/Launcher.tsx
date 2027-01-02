import { useDeltaValue } from '@joinbud/delta-react';
import { useInject } from '@joinbud/react';
import { Search } from 'lucide-react';
import { type KeyboardEvent, type PointerEvent, use, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { type AppId, catalog } from '../apps/catalog.tsx';
import { OverlayContext, useDismiss } from '../prism/components.tsx';
import { useContextMenu } from '../prism/context-menu.tsx';
import { AppIcon } from '../prism/icons.tsx';
import { useLens } from '../prism/lens.ts';
import { useLeave } from '../prism/motion.ts';
import { stageOf, swallowClick, track } from '../prism/track.ts';
import { useAppMenu } from './app-menu.tsx';
import { focusHome } from './Widgets.tsx';
import { Desk } from './desk.ts';

/** Names that start with the words come first, then names and other words that contain them. */
export function find(query: string): AppId[] {
  const q = query.trim().toLowerCase();
  const rank = (id: AppId) => {
    const name = catalog[id].name.toLowerCase();
    return name.startsWith(q) ? 0 : name.includes(q) ? 1 : q.split(/\s+/).every((part) => `${name} ${catalog[id].words}`.split(' ').some((w) => w.startsWith(part))) ? 2 : 3;
  };
  return (Object.keys(catalog) as AppId[]).filter((id) => rank(id) < 3).sort((a, b) => rank(a) - rank(b));
}

/**
 * Every app, with the keyboard ready in the search field. Arrow keys choose and Enter opens.
 * On a phone it stands on the keyboard, with the field at the bottom. As the drawer it waits with the keyboard until the field is pressed.
 */
export function Launcher({ from, drawer, phone }: { drawer: boolean; phone: boolean; from: () => HTMLElement | null }) {
  const desk = useInject(Desk);
  const order = useDeltaValue(desk.order);
  const { root } = use(OverlayContext);
  const box = useRef<HTMLDivElement>(null);
  const menu = useContextMenu();
  const apps = useAppMenu();
  const [query, setQuery] = useState('');
  const [at, setAt] = useState(0);
  const found = find(query);
  const chosen = found[Math.min(at, found.length - 1)];
  useLens(box, { bevel: 20, strength: 44 });
  useLeave(box, phone ? [{ opacity: 1, translate: '0 0' }, { opacity: 0, translate: drawer ? '0 40%' : '0 24px' }] : [{ opacity: 1, scale: 1 }, { opacity: 0, scale: 0.97 }], phone ? 190 : 130);
  // Where the focus was, for Escape.
  const [origin] = useState(() => document.activeElement as HTMLElement);
  useDismiss(box, from, (refocus) => {
    desk.show(null);
    if (!refocus) return;
    origin.focus({ preventScroll: true });
    if (document.activeElement !== origin || origin === document.body) focusHome(from());
  });
  const field = () => box.current!.querySelector('input')!;
  useEffect(() => (drawer ? box.current!.querySelector<HTMLElement>('[role=listbox]')! : field()).focus({ preventScroll: true }), []);
  /** With the keyboard open iOS would move the whole page instead, and take the touch away. */
  useEffect(() => {
    const el = box.current!;
    const stay = (e: TouchEvent) => { if (phone && e.cancelable && el.scrollHeight <= el.clientHeight && !(e.target as Element).closest('input')) e.preventDefault(); };
    el.addEventListener('touchmove', stay, { passive: false });
    return () => el.removeEventListener('touchmove', stay);
  }, [phone, !!root]);
  /** Pushed down, it goes away. */
  const onPointerDown = (down: PointerEvent<HTMLElement>) => {
    const el = down.currentTarget;
    if (!phone || down.button !== 0 || (down.target as Element).closest('input') || el.scrollHeight > el.clientHeight) return;
    const { scale } = stageOf(el);
    let by = 0;
    track(down.nativeEvent, (e) => {
      const dy = (e.clientY - down.clientY) / scale;
      if (!by && dy < 8) return;
      by = Math.max(1, dy);
      el.dataset.held = '';
      el.style.translate = `0 ${by}px`;
    }, (_, cancelled) => {
      if (!by) return;
      swallowClick();
      delete el.dataset.held;
      if (by > 70 && !cancelled) desk.show(null); else el.style.translate = '';
    });
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return;
    const columns = getComputedStyle(box.current!.querySelector('[role=listbox]')!).gridTemplateColumns.split(' ').length;
    const step = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: columns, ArrowUp: -columns }[e.key];
    if (step) { e.preventDefault(); setAt((i) => { const now = Math.min(i, found.length - 1); return found[now + step] ? now + step : now; }); }
    else if (e.key === 'Enter' && chosen) { e.preventDefault(); desk.open(chosen); }
    // Typing searches, also before the field was pressed.
    else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) field().focus({ preventScroll: true });
  };
  return root && createPortal(
    <div ref={box} className="panel launcher" data-drawer={drawer || undefined} role="dialog" aria-label="Apps" tabIndex={-1} onKeyDown={onKeyDown} onPointerDown={onPointerDown} onBlur={(e) => { const to = e.relatedTarget; if (to && to !== from() && !to.closest('.menu') && !e.currentTarget.contains(to)) desk.show(null); }}>
      <label className="launcher-field">
        <Search size={18} />
        <input
          role="combobox" aria-label="Search apps" placeholder="Search apps" aria-expanded="true" aria-controls="launcher-apps" aria-activedescendant={chosen && `launch-${chosen}`}
          autoComplete="off" spellCheck={false} value={query} onChange={(e) => { setQuery(e.target.value); setAt(0); }}
        />
      </label>
      <div id="launcher-apps" role="listbox" aria-label="Apps" tabIndex={-1} aria-activedescendant={chosen && `launch-${chosen}`}>
        {found.map((id) => (
          <div key={id} id={`launch-${id}`} role="option" aria-selected={id === chosen} aria-label={order.includes(id) ? `${catalog[id].name}, running` : catalog[id].name} data-running={order.includes(id) || undefined} onContextMenu={menu(catalog[id].name, () => apps.icon(id, !document.querySelector('.stage[data-mode=compact]')))} onClick={() => desk.open(id)}>
            <AppIcon id={id} size={56} /><span>{catalog[id].name}</span>
          </div>
        ))}
      </div>
      <p className="launcher-none" role="status">{found.length ? '' : `No app matches “${query.trim()}”`}</p>
    </div>,
    root,
  );
}
