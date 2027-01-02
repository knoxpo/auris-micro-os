import { useInject } from '@joinbud/react';
import { Check } from 'lucide-react';
import { type AppId, catalog } from '../apps/catalog.tsx';
import { Settings } from '../platform/settings.ts';
import { Spaces } from '../platform/spaces.ts';
import type { MenuItem } from '../prism/components.tsx';
import { Desk } from './desk.ts';
import { Session } from './session.ts';

/** What can be done with an app, the same wherever its icon or window is. */
export function useAppMenu() {
  const desk = useInject(Desk);
  const session = useInject(Session);
  const settings = useInject(Settings);
  const spaces = useInject(Spaces);
  const close = (id: AppId): MenuItem => ({ label: `Close ${catalog[id].name}`, run: () => session.close(id) });
  const moves = (id: AppId): MenuItem[] => {
    const at = desk.windows.peek()[id]?.space;
    return spaces.list.peek().filter((s) => s.id !== at).map((s) => ({ label: `Move to ${s.name}`, run: () => desk.move(id, s.id) }));
  };
  const keep = (id: AppId): MenuItem => {
    const { pins } = settings.prefs.peek();
    const kept = pins.includes(id);
    return {
      label: 'Keep in dock', icon: kept ? <Check size={15} /> : null, checked: kept,
      run: () => {
        // Its icon goes away with the focus on it.
        const icon = document.querySelector(`.dock [data-app='${id}']`);
        if (kept && !desk.order.peek().includes(id) && icon === document.activeElement) ((icon?.nextElementSibling?.matches('button') ? icon.nextElementSibling : icon?.previousElementSibling) as HTMLElement | null)?.focus();
        settings.patch({ pins: kept ? pins.filter((p) => p !== id) : [...pins, id] });
      },
    };
  };
  return {
    close, moves, keep,
    /** `dock` adds keeping it there, which means nothing on a phone. */
    icon(id: AppId, dock: boolean): MenuItem[] {
      const running = desk.order.peek().includes(id);
      return [
        { label: `Open ${catalog[id].name}`, run: () => desk.open(id) },
        ...(running ? [close(id)] : []),
        ...(running && dock ? moves(id) : []),
        ...(dock ? [keep(id)] : []),
      ];
    },
  };
}
