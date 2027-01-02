import { useDeltaValue } from '@joinbud/delta-react';
import { useInject } from '@joinbud/react';
import type { PointerEvent } from 'react';
import { type AppId, catalog } from '../apps/catalog.tsx';
import { Widgets } from '../platform/widgets.ts';
import { AppIcon } from '../prism/icons.tsx';
import { leave } from '../prism/motion.ts';
import { Desk } from './desk.ts';
import { time, useNow } from './Status.tsx';
import { useContextMenu } from '../prism/context-menu.tsx';
import { useAppMenu } from './app-menu.tsx';
import { stageOf, swallowClick, track } from '../prism/track.ts';
import { phoneGrid, WidgetGrid } from './Widgets.tsx';

/** The phone's home screen. Apps live here and nowhere else, so nothing sits under your thumb inside an app. */
export function Home({ covered, editing }: { covered: boolean; editing: boolean }) {
  const desk = useInject(Desk);
  const widgets = useInject(Widgets);
  const now = useNow();
  const order = useDeltaValue(desk.order);
  const menu = useContextMenu();
  const apps = useAppMenu();
  return (
    <div
      onContextMenu={menu('Home screen', () => (editing ? [] : [{ label: 'Edit widgets', run: () => widgets.edit(true) }, { label: 'Search apps', run: () => desk.show('launcher') }, 'separator', { label: 'Settings', run: () => desk.open('settings') }]))}
      className="home" inert={covered} data-covered={covered || undefined}>
      <header className="home-clock">
        <span>{now.toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'long' })}</span>
        <strong>{time(now)}</strong>
      </header>
      <nav className="home-apps" aria-label="Apps" inert={editing}>
        {(Object.keys(catalog) as AppId[]).map((id) => (
          <button key={id} type="button" data-app={id} onContextMenu={menu(catalog[id].name, () => apps.icon(id, false))} onClick={() => desk.open(id)}><AppIcon id={id} size={58} /><span>{catalog[id].name}</span></button>
        ))}
      </nav>
      <WidgetGrid grid={phoneGrid} editing={editing} />
      {!editing && (
        <div className="home-tools">
          <button type="button" className="home-edit" data-tool="launcher" onClick={() => desk.show('launcher')}>Search</button>
          {order.length > 0 && <button type="button" className="home-edit" data-tool="overview" onClick={() => desk.show('overview')}>Recent apps</button>}
          <button type="button" className="home-edit" data-tool="widgets" onClick={() => widgets.edit(true)}>Edit widgets</button>
        </div>
      )}
    </div>
  );
}

/**
 * The strip at the bottom edge inside an app: swipe up to go home, up and hold for recent apps, sideways to change app.
 * The bar itself is also a button, because a gesture must never be the only way out.
 */
export function HomeBar({ app }: { app: () => HTMLElement | null }) {
  const desk = useInject(Desk);
  const onPointerDown = (down: PointerEvent) => {
    const el = app();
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
      if (up > 90 && e.timeStamp - still.at > 350) desk.show('overview');
      else if (up > 90 || (quick && up > 24)) desk.goHome();
      else if (Math.abs(dx) > 70 && all.length > 1) {
        const shell = el.closest<HTMLElement>('.shell')!;
        leave(el, [{ translate: `${dx}px 0` }, { translate: `${Math.sign(dx) * 100}% 0` }], 240);
        shell.dataset.enter = dx > 0 ? 'left' : 'right';
        setTimeout(() => delete shell.dataset.enter, 400);
        desk.open(dx > 0 ? all.at(-2)! : all[0]!);
      }
    });
  };
  return <div className="home-bar" onPointerDown={onPointerDown}><button type="button" aria-label="Home" onClick={desk.goHome}><i /></button></div>;
}
