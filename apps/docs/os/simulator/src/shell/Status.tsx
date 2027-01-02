import { useDeltaValue } from '@joinbud/delta-react';
import { useInject } from '@joinbud/react';
import { Bell, BellOff, Leaf, LockKeyhole, Moon, MoonStar, Settings as Gear, Sun, Volume1, Volume2, VolumeX, Wifi, WifiOff, X } from 'lucide-react';
import { type PointerEvent, type ReactNode, type RefObject, use, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { createPortal } from 'react-dom';
import { type AppId, catalog } from '../apps/catalog.tsx';
import { type Notice, Notices } from '../platform/notices.ts';
import { Power } from '../platform/host.ts';
import { Settings } from '../platform/settings.ts';
import { Button, IconButton, OverlayContext, useDismiss } from '../prism/components.tsx';
import { AppIcon, AurisMark } from '../prism/icons.tsx';
import { useLens } from '../prism/lens.ts';
import { fade, useLeave } from '../prism/motion.ts';
import { useContextMenu } from '../prism/context-menu.tsx';
import { Desk } from './desk.ts';
import { endings } from './Screens.tsx';
import { Session } from './session.ts';
import { stageOf, swallowClick, track } from '../prism/track.ts';

/** Wakes once a minute, when the display changes. */
export function useNow() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const timer = setTimeout(() => setNow(new Date()), 60_000 - (Date.now() % 60_000) + 5);
    return () => clearTimeout(timer);
  }, [now]);
  return now;
}
export const clock = (now: Date) => now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });

/** Without AM or PM, where the time is large and the two letters would crowd it. */
const bare = new Intl.DateTimeFormat([], { hour: 'numeric', minute: '2-digit' });
export const time = (now: Date) => bare.formatToParts(now).map((p) => (p.type === 'dayPeriod' ? '' : p.value)).join('').trim();

const connection = (change: () => void) => {
  addEventListener('online', change);
  addEventListener('offline', change);
  return () => { removeEventListener('online', change); removeEventListener('offline', change); };
};
/** On only when the simulated switch is on and the browser really has a connection. */
export function useWifi() {
  const real = useSyncExternalStore(connection, () => navigator.onLine);
  return useDeltaValue(useInject(Settings).prefs).wifi && real;
}

/** Opens an app from a panel. If it is in front already nothing else moves focus to it. */
function bring(desk: { open: (id: AppId) => void }, id: AppId) {
  desk.open(id);
  setTimeout(() => {
    const to = document.querySelector<HTMLElement>('.window[data-focused]');
    if (to && !to.contains(document.activeElement)) to.focus({ preventScroll: true });
  });
}

type Open = 'controls' | 'notices' | null;
const SHEET = [{ opacity: 1, translate: '0 0', scale: 1 }, { opacity: 0, translate: '0 -8px', scale: 0.98 }];

function Panel({ label, kind, trigger, close, children }: { label: string; kind: string; trigger: RefObject<HTMLElement | null>; close: () => void; children: ReactNode }) {
  const { root } = use(OverlayContext);
  const box = useRef<HTMLDivElement>(null);
  useLeave(box, SHEET, 140);
  useLens(box, { bevel: 18, strength: 40 });
  useDismiss(box, () => trigger.current, (refocus) => { close(); if (refocus) trigger.current?.focus(); });
  useEffect(() => box.current?.focus({ preventScroll: true }), []);
  return root && createPortal(<div ref={box} className={`panel ${kind}`} role="dialog" aria-label={label} tabIndex={-1} onBlur={(e) => { const to = e.relatedTarget; if (to && to !== trigger.current && !e.currentTarget.contains(to)) close(); }}>{children}</div>, root);
}

function Tile({ on, icon, label, note, onClick }: { on: boolean; icon: ReactNode; label: string; note: string; onClick: () => void }) {
  return <button type="button" className="tile" aria-pressed={on} onClick={onClick}><span className="tile-icon">{icon}</span><span><strong>{label}</strong><small>{note}</small></span></button>;
}
function Level({ label, icon, value, min = 0, onChange }: { label: string; icon: ReactNode; value: number; min?: number; onChange: (v: number) => void }) {
  return (
    <label className="level" style={{ '--fill': `${((value - min) / (100 - min)) * 100}%` } as React.CSSProperties}>
      <span aria-hidden="true">{icon}</span>
      <input type="range" aria-label={label} min={min} max={100} value={value} onChange={(e) => onChange(e.target.valueAsNumber)} />
    </label>
  );
}

function Controls({ scheme, close, back }: { scheme: 'light' | 'dark'; close: () => void; /** Gives the focus to the button it came from, so a question asked next can return it there. */ back: () => void }) {
  const desk = useInject(Desk);
  const settings = useInject(Settings);
  const p = useDeltaValue(settings.prefs);
  const session = useInject(Session);
  const wifi = useWifi();
  const dark = scheme === 'dark';
  return (
    <>
      <div className="tiles">
        <Tile on={wifi} icon={wifi ? <Wifi size={18} /> : <WifiOff size={18} />} label="Wi-Fi" note={!p.wifi ? 'Off' : wifi ? 'Auris Demo' : 'No connection'} onClick={() => settings.patch({ wifi: !p.wifi })} />
        <Tile on={p.quiet} icon={p.quiet ? <BellOff size={18} /> : <Bell size={18} />} label="Do not disturb" note={p.quiet ? 'No banners' : 'Off'} onClick={() => settings.patch({ quiet: !p.quiet })} />
        <Tile on={dark} icon={dark ? <Moon size={18} /> : <Sun size={18} />} label="Dark look" note={dark ? 'On' : 'Off'} onClick={() => fade(() => settings.patch({ mode: dark ? 'light' : 'dark' }))} />
        <Tile on={p.saving} icon={<Leaf size={18} />} label="Power saving" note={p.saving ? 'Effects off' : 'Off'} onClick={() => settings.patch({ saving: !p.saving })} />
      </div>
      <Level label="Brightness" icon={<Sun size={17} />} value={p.brightness} min={20} onChange={(brightness) => settings.patch({ brightness })} />
      <Level label="Sound" icon={p.volume === 0 ? <VolumeX size={17} /> : p.volume < 50 ? <Volume1 size={17} /> : <Volume2 size={17} />} value={p.volume} onChange={(volume) => settings.patch({ volume })} />
      <div className="power" role="group" aria-label="Power">
        {([['Lock', LockKeyhole, session.lock], ['Sleep', MoonStar, session.sleep], ...endings.map(([id, label, Icon]) => [label, Icon, () => session.end(id)] as const)] as const).map(([label, Icon, run]) => (
          <button key={label} type="button" onClick={() => { back(); close(); run(); }}><span><Icon size={17} /></span>{label}</button>
        ))}
      </div>
      <div className="panel-foot">
        <p>Wi-Fi, sound and power are simulated.</p>
        <IconButton label="Open Settings" onClick={() => { close(); bring(desk, 'settings'); }}><Gear size={16} /></IconButton>
      </div>
    </>
  );
}

export const ago = (at: Date, now: Date) => {
  const minutes = Math.round((now.getTime() - at.getTime()) / 60_000);
  return minutes < 1 ? 'Now' : minutes < 60 ? `${minutes} min ago` : clock(at);
};
const GONE = [{ opacity: 1, translate: '0 0' }, { opacity: 0, translate: '40px 0' }];
/** One notification, in the banner or in the list. */
function NoticeCard({ notice, now, onDone }: { notice: Notice; now: Date; onDone?: () => void }) {
  const desk = useInject(Desk);
  const notices = useInject(Notices);
  const box = useRef<HTMLElement>(null);
  useLeave(box, GONE, 160);
  useLens(box, onDone ? null : { bevel: 14, strength: 30 });
  const app = notice.app && notice.app in catalog ? (notice.app as AppId) : undefined;
  const menu = useContextMenu();
  const show = () => { notices.dismiss(notice.id); onDone?.(); bring(desk, app!); };
  const text = <><strong>{notice.title}</strong><span>{notice.body}</span></>;
  return (
    <article ref={box} className="notice" onContextMenu={menu(notice.title, () => [...(app ? [{ label: `Open ${catalog[app].name}`, run: show }] : []), { label: 'Dismiss', run: () => notices.dismiss(notice.id) }])}>
      <span className="notice-icon">{app ? <AppIcon id={app} size={34} /> : <AurisMark size={20} />}</span>
      {app ? <button type="button" className="notice-text" onClick={show}>{text}</button> : <div className="notice-text">{text}</div>}
      <time dateTime={notice.at.toISOString()}>{ago(notice.at, now)}</time>
      <IconButton label={`Dismiss ${notice.title}`} className="notice-close" onClick={() => notices.dismiss(notice.id)}><X size={13} strokeWidth={2.2} /></IconButton>
    </article>
  );
}

function History({ close }: { close: () => void }) {
  const notices = useInject(Notices);
  const list = useDeltaValue(notices.list);
  const now = useNow();
  const head = useRef<HTMLElement>(null);
  useEffect(() => {
    notices.markRead();
    // The dismissed one took the focus with it.
    const panel = head.current!.closest<HTMLElement>('.panel')!;
    if (document.activeElement === document.body) (panel.querySelector<HTMLElement>('.notice:not([data-ghost]) .notice-close') ?? panel).focus();
  }, [list]);
  return (
    <>
      <header ref={head} className="panel-date">
        <div><span>{now.toLocaleDateString([], { weekday: 'long' })}</span><strong>{now.toLocaleDateString([], { day: 'numeric', month: 'long' })}</strong></div>
        {list.length > 0 && <Button className="small" onClick={notices.clear}>Clear all</Button>}
      </header>
      {list.length ? <div className="notices">{list.map((n) => <NoticeCard key={n.id} notice={n} now={now} onDone={close} />)}</div> : <p className="panel-empty"><Bell size={22} strokeWidth={1.5} />You are all caught up</p>}
    </>
  );
}

/** Stays for six seconds, or for as long as it is pointed at or focused. */
function Banner({ bell }: { bell: RefObject<HTMLElement | null> }) {
  const { root } = use(OverlayContext);
  const notices = useInject(Notices);
  // The first one waits until the region exists, or screen readers would not announce it.
  const [ready, setReady] = useState(false);
  useEffect(() => { const timer = setTimeout(() => setReady(true), 60); return () => clearTimeout(timer); }, []);
  const banner = useDeltaValue(notices.banner);
  // A locked or sleeping screen shows no message. It appears once someone is back.
  const active = useDeltaValue(useInject(Power).state) === 'active';
  const notice = ready && active ? banner : null;
  const now = useNow();
  const [held, setHeld] = useState(false);
  const focused = useRef(false);
  // A removed button sends no blur and no pointerleave, so every notice starts afresh.
  useEffect(() => {
    setHeld(false);
    if (focused.current && document.activeElement === document.body) bell.current?.focus();
    focused.current = false;
  }, [notice?.id]);
  useEffect(() => {
    if (!notice || held) return;
    const timer = setTimeout(() => notices.hide(notice.id), 6000);
    return () => clearTimeout(timer);
  }, [notice, held]);
  // Always present, so screen readers hear what appears inside it.
  return root && createPortal(
    <div className="banner" role="status" onPointerEnter={(e) => { if (e.pointerType === 'mouse') setHeld(true); }} onPointerLeave={() => setHeld(false)}
      onFocus={() => { focused.current = true; setHeld(true); }} onBlur={() => { focused.current = false; setHeld(false); }}>
      {notice && <NoticeCard key={notice.id} notice={notice} now={now} />}
    </div>,
    root,
  );
}

/** Notifications and quick controls, from two buttons in the top right corner, or from either half of a phone's status bar. */
export function Status({ scheme, phone, home }: { scheme: 'light' | 'dark'; phone?: boolean; home?: boolean }) {
  const prefs = useDeltaValue(useInject(Settings).prefs);
  const notices = useInject(Notices);
  const unread = useDeltaValue(notices.list).filter((n) => !n.read).length;
  const wifi = useWifi();
  const now = useNow();
  const [open, setOpen] = useState<Open>(null);
  const buttons = { controls: useRef<HTMLButtonElement>(null), notices: useRef<HTMLButtonElement>(null) };
  const toggle = (which: 'controls' | 'notices') => setOpen((was) => (was === which ? null : which));
  useEffect(() => { const shown = notices.banner.peek(); if (open && shown) notices.hide(shown.id); }, [open]);

  // Pulling the phone's status bar down opens the half that was pulled. Both halves are buttons too.
  const pull = (down: PointerEvent<HTMLElement>) => {
    if (!phone || down.button !== 0) return;
    const stage = stageOf(down.currentTarget);
    const from = stage.point(down);
    let far = false;
    track(down.nativeEvent, (e) => {
      if (far || stage.point(e).y - from.y < 36) return;
      far = true;
      setOpen(from.x < stage.width / 2 ? 'notices' : 'controls');
    }, () => { if (far) swallowClick(); });
  };

  const day = now.toLocaleDateString([], { weekday: 'short', day: 'numeric', month: 'short' });
  const sound = prefs.volume === 0 ? <VolumeX size={16} /> : <Volume2 size={16} />;
  const controls = (
    <button ref={buttons.controls} type="button" className="bar-item status-icons" aria-label={['Quick controls', wifi ? 'Online' : 'Offline', prefs.saving && 'Power saving on', prefs.quiet && 'Do not disturb on', prefs.volume === 0 && 'Muted'].filter(Boolean).join('. ')} aria-haspopup="dialog" aria-expanded={open === 'controls'} onClick={() => toggle('controls')}>
      {prefs.saving && <Leaf size={15} />}{prefs.quiet && <BellOff size={15} />}{!phone && sound}{wifi ? <Wifi size={16} /> : <WifiOff size={16} />}
    </button>
  );
  const bell = (
    <button ref={buttons.notices} type="button" className="bar-item when" aria-label={`Notifications${unread ? `, ${unread} unread` : ''}. ${day} ${clock(now)}`} aria-haspopup="dialog" aria-expanded={open === 'notices'} onClick={() => toggle('notices')}>
      {home ? <Bell size={17} /> : <time dateTime={now.toISOString().slice(0, 16)}>{!phone && <span>{day}</span>}{clock(now)}</time>}
      {unread > 0 && <i className="unread" />}
    </button>
  );
  return (
    <>
      {phone ? <header className="phone-status" data-home={home || undefined} onPointerDown={pull}>{bell}{controls}</header> : <div className="status">{controls}{bell}</div>}
      <Banner bell={buttons.notices} />
      {open === 'controls' && <Panel label="Quick controls" kind="controls" trigger={buttons.controls} close={() => setOpen(null)}><Controls scheme={scheme} close={() => setOpen(null)} back={() => buttons.controls.current?.focus()} /></Panel>}
      {open === 'notices' && <Panel label="Notifications" kind="history" trigger={buttons.notices} close={() => setOpen(null)}><History close={() => setOpen(null)} /></Panel>}
    </>
  );
}
