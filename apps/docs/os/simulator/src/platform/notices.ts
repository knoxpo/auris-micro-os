import { signal } from '@joinbud/delta';
import { inject, onDispose, service } from '@joinbud/di';
import { Settings } from './settings.ts';

export interface Notice { id: number; title: string; body: string; at: Date; read: boolean; /** App to open when it is pressed. */ app?: string }

/** Notification history for one boot, newest first. `banner` is the one on screen right now. */
export const Notices = service(
  () => {
    const settings = inject(Settings);
    const list = signal<readonly Notice[]>([]);
    const banner = signal<Notice | null>(null);
    let next = 0;
    const push = (notice: Pick<Notice, 'title' | 'body' | 'app'>) => {
      const entry: Notice = { ...notice, id: ++next, at: new Date(), read: false };
      list.update((all) => [entry, ...all].slice(0, 50));
      // Do not disturb keeps the history and skips the banner.
      if (!settings.prefs.peek().quiet) banner.set(entry);
    };
    const hide = (id: number) => { if (banner.peek()?.id === id) banner.set(null); };

    const network = () => push(navigator.onLine
      ? { title: 'Back online', body: 'Your browser has a connection again.' }
      : { title: 'You are offline', body: 'Auris keeps working. Nothing here needs the network.' });
    globalThis.addEventListener?.('online', network);
    globalThis.addEventListener?.('offline', network);
    onDispose(() => {
      globalThis.removeEventListener?.('online', network);
      globalThis.removeEventListener?.('offline', network);
    });

    return {
      list: list.asReadonly(), banner: banner.asReadonly(), push, hide,
      dismiss(id: number) { hide(id); list.update((all) => all.filter((n) => n.id !== id)); },
      clear() { banner.set(null); list.set([]); },
      markRead() { if (list.peek().some((n) => !n.read)) list.update((all) => all.map((n) => ({ ...n, read: true }))); },
    };
  },
  { name: 'Notices' },
);
