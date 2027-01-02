import { useInject } from '@joinbud/react';
import { Check } from 'lucide-react';
import type { KeyboardEvent, PointerEvent } from 'react';
import { type AppId, catalog } from '../apps/catalog.tsx';
import { SettingsState } from '../apps/settings/Settings.tsx';
import { MAX_SPACES } from '../core/spaces.ts';
import { clamp, fits, type Mode, type Rect, type Snap } from '../core/wm.ts';
import { Settings } from '../platform/settings.ts';
import { Spaces } from '../platform/spaces.ts';
import { Widgets } from '../platform/widgets.ts';
import { MenuButton, type MenuItem } from '../prism/components.tsx';
import { AurisMark } from '../prism/icons.tsx';
import type { DockEdge } from '../prism/tokens.ts';
import { useAppMenu } from './app-menu.tsx';
import { Desk } from './desk.ts';
import { endings } from './Screens.tsx';
import { Session } from './session.ts';
import { Status } from './Status.tsx';

export const dockEdges: readonly (readonly [DockEdge, string])[] = [['bottom', 'Bottom'], ['left', 'Left'], ['right', 'Right'], ['top', 'Top']];
const slots: readonly (readonly [Snap, string])[] = [
  ['full', 'Fill the screen'], ['left', 'Left half'], ['right', 'Right half'],
  ['top-left', 'Top left quarter'], ['top-right', 'Top right quarter'], ['bottom-left', 'Bottom left quarter'], ['bottom-right', 'Bottom right quarter'],
];

/** With one menu open, pointing at another or pressing an arrow key moves to it. */
function switchMenu(bar: HTMLElement, pick: (all: HTMLButtonElement[], open: number) => HTMLButtonElement | undefined) {
  const all = [...bar.querySelectorAll<HTMLButtonElement>('.bar-item')];
  const open = all.findIndex((b) => b.ariaExpanded === 'true');
  const next = open < 0 ? undefined : pick(all, open);
  if (!next || next === all[open]) return;
  all[open]!.click();
  next.click();
}

/** Text straight on the wallpaper. No box, no border, no blur. */
export function MenuBar({ front, mode, scheme, area, free }: { front: AppId | undefined; mode: Mode; scheme: 'light' | 'dark'; area: Rect; /** Where the front window floats. */ free: Rect | undefined }) {
  const desk = useInject(Desk);
  const settings = useInject(Settings);
  const widgets = useInject(Widgets);
  const spaces = useInject(Spaces);
  const session = useInject(Session);
  const { keep } = useAppMenu();
  const app = front && catalog[front];
  const showSettings = (section: 'about' | null) => {
    desk.open('settings');
    if (section) desk.injector('settings')!.get(SettingsState).section.set(section);
  };
  const check = (on: boolean) => (on ? <Check size={15} /> : null);
  const system = (): MenuItem[] => [
    { label: 'About Auris', run: () => showSettings('about') },
    { label: 'Settings', run: () => showSettings(null) },
    { label: 'Edit widgets', run: () => widgets.edit(true) },
    'separator',
    { label: 'Apps', shortcut: 'Ctrl Alt Space', run: () => desk.show('launcher') },
    { label: 'Overview', shortcut: 'Ctrl Alt Tab', run: () => desk.show('overview') },
    { label: 'New workspace', disabled: spaces.list.peek().length >= MAX_SPACES, run: () => { const made = spaces.add(); if (made) desk.go(made.id); } },
    ...(spaces.list.peek().length > 1 ? spaces.list.peek().map((s): MenuItem => ({ label: s.name, icon: check(s.id === desk.space.peek()), checked: s.id === desk.space.peek(), run: () => desk.go(s.id) })) : []),
    'separator',
    ...dockEdges.map(([dock, label]): MenuItem => {
      const on = settings.prefs.peek().dock === dock;
      return { label: `Dock at ${label.toLowerCase()}`, icon: check(on), checked: on, run: () => settings.patch({ dock }) };
    }),
    'separator',
    { label: 'Lock', run: session.lock },
    { label: 'Sleep', run: session.sleep },
    ...endings.map(([id, label]): MenuItem => ({ label, run: () => session.end(id) })),
  ];
  /** Everything dragging can do, without dragging. */
  const layout = (id: AppId): MenuItem[] => {
    const snap = desk.windows.peek()[id]?.snap;
    const now = free!;
    const grow = (by: number) => {
      // Limits the size first, so a window that cannot shrink or grow any more does not wander either.
      const { width, height } = clamp({ ...now, width: now.width + by * 2, height: now.height + by * 1.5 }, area);
      desk.place(id, { bounds: clamp({ x: now.x - (width - now.width) / 2, y: now.y - (height - now.height) / 2, width, height }, area) });
    };
    return [
      ...slots.filter(([to]) => fits(to, area)).map(([to, label]): MenuItem => ({ label, icon: check(snap === to), checked: snap === to, run: () => desk.place(id, { snap: to }) })),
      'separator',
      { label: 'Centre', run: () => desk.place(id, { bounds: clamp({ ...now, x: area.x + (area.width - now.width) / 2, y: area.y + (area.height - now.height) / 2 }, area) }) },
      { label: 'Larger', run: () => grow(40) },
      { label: 'Smaller', run: () => grow(-40) },
      { label: 'Use arrow keys', shortcut: 'Shift resizes', run: () => document.querySelector<HTMLElement>('.window[data-focused]')?.focus() },
      { label: 'Restore', disabled: !snap, run: () => desk.place(id, {}) },
    ];
  };
  const onPointerOver = (e: PointerEvent<HTMLElement>) => {
    const over = (e.target as Element).closest<HTMLButtonElement>('.bar-item');
    if (over && e.pointerType === 'mouse') switchMenu(e.currentTarget, () => over);
  };
  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
    if (step) switchMenu(e.currentTarget, (all, open) => all.at((open + step) % all.length));
  };
  return (
    <header className="menu-bar">
      <nav aria-label="Menu bar" onPointerOver={onPointerOver} onKeyDown={onKeyDown}>
        <MenuButton label="Auris" className="bar-item mark" items={system}><AurisMark size={15} /></MenuButton>
        {app && front && (
          <>
            <MenuButton label={app.name} className="bar-item app-name" items={() => [
              { label: 'Minimise', run: () => desk.minimise(front) }, { label: `Close ${app.name}`, run: () => session.close(front) }, 'separator', keep(front),
              ...(spaces.list.peek().length > 1 ? ['separator' as const, ...spaces.list.peek().filter((s) => s.id !== desk.space.peek()).map((s): MenuItem => ({ label: `Move to ${s.name}`, run: () => desk.move(front, s.id) }))] : []),
            ]}>{app.name}</MenuButton>
            {app.menus?.map(({ label, items }) => (
              <MenuButton key={label} label={label} className="bar-item" items={() => items(desk.injector(front)!).map((item) => (item === 'separator' ? item : { ...item, icon: item.checked === undefined ? item.icon : check(item.checked) }))}>{label}</MenuButton>
            ))}
            {mode === 'expanded' && <MenuButton label="Window" className="bar-item" items={() => layout(front)}>Window</MenuButton>}
          </>
        )}
      </nav>
      <Status scheme={scheme} />
    </header>
  );
}
