import { useDeltaValue } from '@joinbud/delta-react';
import { useInject } from '@joinbud/react';
import { Search } from 'lucide-react';
import { type KeyboardEvent, use, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { type AppId, catalog } from '../apps/catalog.tsx';
import { OverlayContext, useDismiss } from '../prism/components.tsx';
import { useContextMenu } from '../prism/context-menu.tsx';
import { AppIcon } from '../prism/icons.tsx';
import { useLens } from '../prism/lens.ts';
import { useLeave } from '../prism/motion.ts';
import { useAppMenu } from './app-menu.tsx';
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

/** Every app, with the keyboard ready in the search field. Arrow keys choose and Enter opens. */
export function Launcher({ from }: { from: () => HTMLElement | null }) {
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
  useLeave(box, [{ opacity: 1, scale: 1 }, { opacity: 0, scale: 0.97 }], 130);
  // Where the focus was, for Escape.
  const [origin] = useState(() => document.activeElement as HTMLElement);
  useDismiss(box, from, (refocus) => {
    desk.show(null);
    if (!refocus) return;
    origin.focus({ preventScroll: true });
    if (document.activeElement !== origin || origin === document.body) from()?.focus();
  });
  useEffect(() => box.current?.querySelector('input')!.focus({ preventScroll: true }), []);
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return;
    const columns = getComputedStyle(box.current!.querySelector('[role=listbox]')!).gridTemplateColumns.split(' ').length;
    const step = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: columns, ArrowUp: -columns }[e.key];
    if (step) { e.preventDefault(); setAt((i) => { const now = Math.min(i, found.length - 1); return found[now + step] ? now + step : now; }); }
    else if (e.key === 'Enter' && chosen) { e.preventDefault(); desk.open(chosen); }
  };
  return root && createPortal(
    <div ref={box} className="panel launcher" role="dialog" aria-label="Apps" onBlur={(e) => { const to = e.relatedTarget; if (to && to !== from() && !to.closest('.menu') && !e.currentTarget.contains(to)) desk.show(null); }}>
      <label className="launcher-field">
        <Search size={18} />
        <input
          role="combobox" aria-label="Search apps" placeholder="Search apps" aria-expanded="true" aria-controls="launcher-apps" aria-activedescendant={chosen && `launch-${chosen}`}
          autoComplete="off" spellCheck={false} value={query} onChange={(e) => { setQuery(e.target.value); setAt(0); }} onKeyDown={onKeyDown}
        />
      </label>
      <div id="launcher-apps" role="listbox" aria-label="Apps">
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
