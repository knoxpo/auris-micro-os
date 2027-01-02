import { useDeltaValue } from '@joinbud/delta-react';
import { useInject } from '@joinbud/react';
import { Check, LayoutGrid, SquareStack } from 'lucide-react';
import { type PointerEvent, useLayoutEffect, useRef, useState } from 'react';
import { type AppId, catalog } from '../apps/catalog.tsx';
import { Runtime } from '../platform/runtime.ts';
import { Settings } from '../platform/settings.ts';
import type { MenuItem } from '../prism/components.tsx';
import { useContextMenu } from '../prism/context-menu.tsx';
import { AppIcon } from '../prism/icons.tsx';
import { useLens } from '../prism/lens.ts';
import { ease, play } from '../prism/motion.ts';
import type { DockEdge } from '../prism/tokens.ts';
import { useAppMenu } from './app-menu.tsx';
import { Desk } from './desk.ts';
import { dockEdges } from './MenuBar.tsx';
import { stageOf, swallowClick, track } from '../prism/track.ts';

/** From each edge towards the middle of the screen. */
const inward: Record<DockEdge, [number, number]> = { bottom: [0, -1], top: [0, 1], left: [1, 0], right: [-1, 0] };

/** Pinned apps, then whatever else is running, then all apps and the overview. Drag it to any edge. The dock menu, the Auris menu and Settings move it without dragging. */
export function Dock({ front }: { front: AppId | undefined }) {
  const desk = useInject(Desk);
  const settings = useInject(Settings);
  const { dock: edge, pins } = useDeltaValue(settings.prefs);
  const over = useDeltaValue(desk.over);
  const order = useDeltaValue(desk.order);
  const running = useDeltaValue(useInject(Runtime).ids).map((i) => i.split('#')[0]!);
  const ids = [...pins, ...running.filter((id) => !pins.includes(id))].filter((id) => id in catalog) as AppId[];
  const dock = useRef<HTMLElement>(null);
  const [target, setTarget] = useState<DockEdge | null>(null);
  const menu = useContextMenu();
  const apps = useAppMenu();

  useLens(dock, { bevel: 22, strength: 44 });
  // On a new edge the dock slides in from outside the screen.
  const was = useRef(edge);
  useLayoutEffect(() => {
    if (was.current === edge) return;
    was.current = edge;
    const [x, y] = inward[edge];
    play(dock.current!, [{ translate: `${x * -90}px ${y * -90}px` }, { translate: '0 0' }], 300);
  }, [edge]);
  /** The icon answers the press at once, also when its app is already in front. */
  const launch = (id: AppId, button: HTMLElement) => {
    const [x, y] = inward[edge];
    play(button.querySelector('.app-icon')!, [{ translate: '0 0' }, { translate: `${x * 9}px ${y * 9}px`, offset: 0.4, easing: ease.move }, { translate: '0 0' }], 320, 'ease-out');
    desk.open(id);
  };

  const onPointerDown = (down: PointerEvent) => {
    if (down.button !== 0) return;
    const el = dock.current!;
    const stage = stageOf(el);
    const from = stage.point(down);
    let to: DockEdge | null = null;
    track(down.nativeEvent, (e) => {
      if (!dock.current) return;
      const p = stage.point(e);
      if (!to && Math.hypot(p.x - from.x, p.y - from.y) < 10) return;
      const away: Record<DockEdge, number> = { left: p.x / stage.width, right: 1 - p.x / stage.width, top: p.y / stage.height, bottom: 1 - p.y / stage.height };
      to = (Object.keys(away) as DockEdge[]).reduce((a, b) => (away[b] < away[a] ? b : a));
      el.dataset.dragging = '';
      el.style.translate = `${p.x - from.x}px ${p.y - from.y}px`;
      setTarget(to);
    }, (_, cancelled) => {
      if (!to || !dock.current) return;
      el.style.translate = '';
      // On a new edge the old offset means nothing, so commit its removal before transitions come back.
      if (!cancelled && to !== el.dataset.edge) el.getBoundingClientRect();
      delete el.dataset.dragging;
      setTarget(null);
      if (!cancelled) { settings.patch({ dock: to }); swallowClick(); }
    });
  };
  const openMenu = (e: React.MouseEvent) => {
    const id = (e.target as Element).closest<HTMLElement>('[data-app]')?.dataset.app as AppId | undefined;
    menu('Dock', () => [
      ...(id ? [...apps.icon(id, true), 'separator' as const] : []),
      ...dockEdges.map(([to, label]): MenuItem => ({ label: `Dock at ${label.toLowerCase()}`, icon: edge === to ? <Check size={15} /> : null, checked: edge === to, run: () => settings.patch({ dock: to }) })),
    ])(e);
  };

  return (
    <>
      {target && <div className="dock-target" data-edge={target} style={{ '--long': `${Math.max(dock.current!.offsetWidth, dock.current!.offsetHeight)}px` } as React.CSSProperties} />}
      <nav
        ref={dock} className="dock" data-edge={edge} aria-label="Dock" onContextMenu={openMenu}
        onPointerDown={onPointerDown}
      >
        {ids.map((id) => (
          <button
            key={id} type="button" data-app={id} data-label={catalog[id].name} aria-label={order.includes(id) ? `${catalog[id].name}, running` : catalog[id].name}
            aria-current={id === front || undefined} data-running={order.includes(id) || undefined} onClick={(e) => launch(id, e.currentTarget)}
          >
            <AppIcon id={id} size={50} />
          </button>
        ))}
        <hr />
        <button type="button" className="dock-tool" data-tool="launcher" data-label="Apps" aria-label="Apps" aria-haspopup="dialog" aria-expanded={over === 'launcher'} onClick={() => desk.show(over === 'launcher' ? null : 'launcher')}><i><LayoutGrid size={23} strokeWidth={1.8} /></i></button>
        <button type="button" className="dock-tool" data-tool="overview" data-label="Overview" aria-label="Overview" aria-pressed={over === 'overview'} onClick={() => desk.show(over === 'overview' ? null : 'overview')}><i><SquareStack size={23} strokeWidth={1.8} /></i></button>
      </nav>
    </>
  );
}
