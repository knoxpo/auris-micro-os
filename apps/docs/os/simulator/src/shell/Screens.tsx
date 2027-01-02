import { useDeltaValue } from '@joinbud/delta-react';
import { useInject } from '@joinbud/react';
import { Bell, LogOut, Power as PowerIcon, RotateCcw, UserRound } from 'lucide-react';
import { type PointerEvent, type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { catalog } from '../apps/catalog.tsx';
import type { Host } from '../platform/host.ts';
import { Notices } from '../platform/notices.ts';
import { Settings } from '../platform/settings.ts';
import { Button, Dialog, onlyFirst } from '../prism/components.tsx';
import { AurisMark } from '../prism/icons.tsx';
import { ease, leave, moves } from '../prism/motion.ts';
import { Wallpaper } from '../prism/Wallpaper.tsx';
import { type Ending, Session } from './session.ts';
import { time, useNow } from './Status.tsx';
import { stageOf, swallowClick, track } from '../prism/track.ts';

const FADE: Keyframe[] = [{ opacity: 1 }, { opacity: 0 }];

/** Covers the whole simulated screen. It takes the focus, Enter presses its main button, and an inert copy fades out when it goes. */
function Screen({ kind, label, children, frames = FADE, ...rest }: { kind: string; label: string; children: ReactNode; frames?: Keyframe[]; onPointerDown?: (e: PointerEvent<HTMLElement>) => void }) {
  const box = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const el = box.current!;
    el.focus({ preventScroll: true });
    return () => leave(el, frames, 320);
  }, []);
  return <section ref={box} className={`screen ${kind}`} aria-label={label} tabIndex={-1} onClickCapture={onlyFirst} onKeyDown={(e) => { if (e.target === e.currentTarget && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); if (!e.repeat) e.currentTarget.querySelector<HTMLElement>('[data-first]')?.click(); } }} {...rest}>{children}</section>;
}

function Clock() {
  const now = useNow();
  return (
    <header className="home-clock">
      <span>{now.toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'long' })}</span>
      <strong>{time(now)}</strong>
    </header>
  );
}

const Backdrop = ({ scheme }: { scheme: 'light' | 'dark' }) => (useDeltaValue(useInject(Settings).prefs).wallpaper === 'dawn' ? <Wallpaper scheme={scheme} /> : null);

/** What the simulated start goes through. The first two are only named; the rest have really happened by the time they are read. */
const steps = ['Simulated hardware check', 'Simulated kernel start', 'Preferences and widgets read', 'Apps, windows and notifications ready', 'Waiting for someone to log in'];

/** The wait is for the eyes only. It can be skipped, and with motion off there is none. */
function Starting({ ready }: { ready: () => void }) {
  const line = useRef<HTMLDivElement>(null);
  const [details, setDetails] = useState(false);
  const [over, setOver] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setOver(true), moves(line.current!) ? 1400 : 0);
    return () => clearTimeout(timer);
  }, []);
  useEffect(() => { if (over && !details) ready(); }, [over, details]);
  return (
    <Screen kind="starting" label="Starting">
      <AurisMark size={64} />
      <div className="horizon" ref={line} aria-hidden="true"><i /></div>
      <p role="status">Starting Auris</p>
      {details && <ol>{steps.map((s) => <li key={s}>{s}</li>)}</ol>}
      <div className="screen-foot">
        {details ? <button type="button" data-first onClick={ready}>Continue</button> : <button type="button" data-first onClick={ready}>Skip</button>}
        {!details && <button type="button" onClick={(e) => { e.currentTarget.closest('section')!.focus(); setDetails(true); }}>Show details</button>}
      </div>
    </Screen>
  );
}

function Ended({ text, ready }: { text: string; ready: () => void }) {
  useEffect(() => { const timer = setTimeout(ready, 700); return () => clearTimeout(timer); }, []);
  return <Screen kind="starting" label={text}><AurisMark size={64} /><p role="status">{text}</p></Screen>;
}

function PowerOff({ on }: { on: () => void }) {
  return (
    <Screen kind="starting" label="Powered off">
      <button type="button" className="power-on" data-first onClick={on}><i><PowerIcon size={30} strokeWidth={1.75} /></i>Turn on</button>
      <p className="screen-note">Auris is off. Your own computer is not.</p>
    </Screen>
  );
}

function Recovery({ host }: { host: Host }) {
  const settings = useInject(Settings);
  const problem = useDeltaValue(host.problem);
  const again = () => host.power.send('power-on');
  return (
    <Screen kind="starting recovery" label="Recovery">
      <AurisMark size={44} />
      <h1>Auris could not start</h1>
      <p role="alert">{problem}</p>
      <div className="recovery-actions">
        <button type="button" data-first onClick={again}>Try again</button>
        <button type="button" onClick={() => { settings.reset(); again(); }}>Reset appearance and try again</button>
        <button type="button" onClick={() => host.power.send('shutdown')}>Turn off</button>
      </div>
    </Screen>
  );
}

function Sleeping({ wake }: { wake: () => void }) {
  // Any key wakes it, wherever the focus is.
  useEffect(() => {
    // Not the key that put it to sleep, still held down.
    const onKey = (e: KeyboardEvent) => { if (!e.repeat) wake(); };
    addEventListener('keydown', onKey);
    return () => removeEventListener('keydown', onKey);
  }, []);
  return <Screen kind="sleeping" label="Asleep"><button type="button" data-first onClick={wake}>Press anywhere to wake</button></Screen>;
}

/** Login and lock look alike on purpose: the same place, before and during a session. */
function Entrance({ locked, scheme, enter, children }: { locked: boolean; scheme: 'light' | 'dark'; enter: () => void; children: ReactNode }) {
  const pull = (down: PointerEvent<HTMLElement>) => {
    const el = down.currentTarget;
    if (down.button !== 0 || (down.target as Element).closest('button')) return;
    const { scale } = stageOf(el);
    let up = 0;
    track(down.nativeEvent, (e) => {
      up = Math.max(0, down.clientY - e.clientY) / scale;
      el.style.setProperty('--up', `${-up}px`);
    }, (_, cancelled) => {
      if (up > 8) swallowClick();
      if (!cancelled && up > 110) enter(); else el.style.removeProperty('--up');
    });
  };
  return (
    <Screen
      kind="entrance" label={locked ? 'Locked' : 'Log in'} onPointerDown={pull}
      frames={[{ opacity: 1, translate: '0 0', easing: ease.move }, { opacity: 0, translate: '0 -6%' }]}
    >
      <Backdrop scheme={scheme} />
      <div className="entrance">
        <Clock />
        <div className="entrance-who">
          <span className="avatar"><UserRound size={34} strokeWidth={1.6} /></span>
          <strong>Demo</strong>
          <button type="button" className="entrance-go" data-first onClick={enter}>{locked ? 'Unlock' : 'Log in'}</button>
          <p>Auris OS is coming soon. This is a simulation, without a password.</p>
        </div>
        <div className="screen-foot">{children}</div>
      </div>
    </Screen>
  );
}

function Locked({ scheme, unlock }: { scheme: 'light' | 'dark'; unlock: () => void }) {
  const session = useInject(Session);
  const unread = useDeltaValue(useInject(Notices).list).filter((n) => !n.read).length;
  return (
    <Entrance locked scheme={scheme} enter={unlock}>
      {/* How many, never what they say. */}
      {unread > 0 && <p className="lock-notices" role="status"><Bell size={15} />{unread === 1 ? '1 notification' : `${unread} notifications`}</p>}
      <button type="button" onClick={() => session.end('logout')}><LogOut size={16} />Log out</button>
      <button type="button" onClick={() => session.end('shutdown')}><PowerIcon size={16} />Shut down</button>
    </Entrance>
  );
}

/** It appears where Skip was, so a press meant for Skip that comes a moment late does nothing. */
function ShutDown({ run }: { run: () => void }) {
  const since = useRef(performance.now());
  return <button type="button" onClick={(e) => { if (!e.detail || performance.now() - since.current > 500) run(); }}><PowerIcon size={16} />Shut down</button>;
}

/** Everything that is not the shell. Rendered over it, so a locked session stays exactly as it was. */
export function Screens({ host, scheme }: { host: Host; scheme: 'light' | 'dark' }) {
  const state = useDeltaValue(host.power.state);
  const { send } = host.power;
  switch (state) {
    case 'off': return <PowerOff key={state} on={() => send('power-on')} />;
    case 'booting': return <Starting key={state} ready={() => send('ready')} />;
    case 'recovery': return <Recovery key={state} host={host} />;
    case 'login': return <Entrance key={state} locked={false} scheme={scheme} enter={() => send('enter')}><ShutDown run={() => send('shutdown')} /></Entrance>;
    case 'locked': return <Locked key={state} scheme={scheme} unlock={() => send('unlock')} />;
    case 'sleeping': return <Sleeping key={state} wake={() => send('wake')} />;
    case 'restarting': return <Ended key={state} text="Restarting" ready={() => send('ready')} />;
    case 'stopping': return <Ended key={state} text="Shutting down" ready={() => send('ready')} />;
    case 'active': return null;
  }
}

const then: Record<Ending | 'close', string> = { close: 'closing', logout: 'logging out', restart: 'restarting', shutdown: 'shutting down' };
/** Asked before unsaved work would be lost, in a session and on the lock screen. */
export function SaveQuestion() {
  const session = useInject(Session);
  const q = useDeltaValue(session.question);
  if (!q) return null;
  const names = new Intl.ListFormat('en').format(q.unsaved.map((id) => catalog[id].name));
  return (
    <Dialog
      title={`Save changes in ${names} before ${then[q.then]}?`} description="Changes you do not save are lost." onDismiss={session.cancel}
      actions={(
        <>
          <Button disabled={q.saving} onClick={session.cancel}>Cancel</Button>
          <Button variant="danger" disabled={q.saving} onClick={session.discard}>Discard</Button>
          <Button variant="primary" busy={q.saving} onClick={session.save}>{q.unsaved.length > 1 ? 'Save all' : 'Save'}</Button>
        </>
      )}
    >
      {q.failed && <p className="error" role="alert">{names} could not be saved. Nothing was closed.</p>}
    </Dialog>
  );
}

/** In quick controls, and the only such place on a phone. */
export const endings: readonly (readonly [Ending, string, typeof LogOut])[] = [['logout', 'Log out', LogOut], ['restart', 'Restart', RotateCcw], ['shutdown', 'Shut down', PowerIcon]];
