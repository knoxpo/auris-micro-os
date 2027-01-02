import { useDeltaValue } from '@joinbud/delta-react';
import { useInject } from '@joinbud/react';
import { ArrowRight, Bell, BellOff, ChevronDown, Delete, Eye, EyeOff, LogOut, Power, SquarePen, UserRound, Wifi, WifiOff } from 'lucide-react';
import { type CSSProperties, type KeyboardEvent, type PointerEvent, type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { Notices } from '../platform/notices.ts';
import { DEMO_CODE, People, people, type PersonId, personOf } from '../platform/people.ts';
import { Settings } from '../platform/settings.ts';
import { useLens } from '../prism/lens.ts';
import { ease, moves, play } from '../prism/motion.ts';
import { accents } from '../prism/tokens.ts';
import { stageOf, swallowClick, track } from '../prism/track.ts';
import { Wallpaper } from '../prism/Wallpaper.tsx';
import { Desk } from './desk.ts';
import { Screen } from './Screen.tsx';
import { type Ending, Session } from './session.ts';
import { time, useNow, useWifi } from './Status.tsx';

/* On the front: the time, and what may be seen without logging in */

function Clock() {
  const now = useNow();
  return (
    <header className="home-clock">
      <span>{now.toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'long' })}</span>
      <strong>{time(now)}</strong>
    </header>
  );
}

function Card({ className = '', label, children }: { className?: string; label: string; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  useLens(box, { bevel: 18, strength: 34 });
  return <div ref={box} className={`lock-card ${className}`} role="img" aria-label={label}>{children}</div>;
}

/** Nothing here belongs to anybody: the day, the week and the connection. */
function Cards() {
  const now = useNow();
  const wifi = useWifi();
  const gone = Math.round(((now.getHours() * 60 + now.getMinutes()) / 1440) * 100);
  const days = Array.from({ length: 7 }, (_, i) => new Date(now.getFullYear(), now.getMonth(), now.getDate() - 3 + i));
  return (
    <div className="lock-cards">
      <Card className="lock-ring" label={`${gone}% of the day has passed`}>
        <svg viewBox="0 0 64 64" aria-hidden="true"><circle cx="32" cy="32" r="27" pathLength="100" /><circle className="lock-gone" cx="32" cy="32" r="27" pathLength="100" strokeDasharray={`${gone} 100`} /></svg>
        <span><b>{gone}</b>%</span>
      </Card>
      <Card className="lock-week" label={`Today is ${now.toLocaleDateString([], { weekday: 'long', day: 'numeric' })}`}>
        {days.map((day, i) => <span key={+day} data-today={i === 3 || undefined}><small>{day.toLocaleDateString([], { weekday: 'narrow' })}</small><b>{day.getDate()}</b></span>)}
      </Card>
      <Card className="lock-wifi" label={wifi ? 'Connected' : 'No connection'}>{wifi ? <Wifi size={24} /> : <WifiOff size={24} />}<small>{wifi ? 'Online' : 'Offline'}</small></Card>
    </div>
  );
}

/* Who it is */

/** Which way a finger goes, once it has gone far enough to tell. */
const sideways = (from: { clientX: number; clientY: number }, to: { clientX: number; clientY: number }, scale: number) => {
  const [x, y] = [Math.abs(to.clientX - from.clientX) / scale, Math.abs(to.clientY - from.clientY) / scale];
  return Math.hypot(x, y) < 8 ? undefined : x > y;
};

/** Everybody in a row, with the chosen one large in the middle. Press one, pull the row sideways, or use the arrow keys. */
function Who({ id, locked, choose }: { id: PersonId; /** Somebody is logged in, and another choice would log them out. */ locked: boolean; choose: (id: PersonId) => void }) {
  const row = useRef<HTMLDivElement>(null);
  const index = people.findIndex((p) => p.id === id);
  const all = people.length;
  const half = all >> 1;
  /** The row has no ends, so everybody else is always beside the chosen one and in view. */
  const go = (to: number) => { const next = people[(to + all) % all]!; if (next.id !== id) choose(next.id); };
  const pull = (down: PointerEvent<HTMLDivElement>) => {
    if (down.button !== 0) return;
    const el = down.currentTarget;
    const { scale } = stageOf(el);
    let dx = 0;
    let mine: boolean | undefined;
    track(down.nativeEvent, (e) => {
      mine ??= sideways(down, e, scale);
      if (!mine) return; // up and down belong to the sheet
      dx = (e.clientX - down.clientX) / scale;
      el.dataset.pulling = '';
      el.style.setProperty('--drag', `${dx}px`);
    }, (_, cancelled) => {
      if (!mine) return;
      delete el.dataset.pulling;
      el.style.removeProperty('--drag');
      swallowClick();
      if (!cancelled && Math.abs(dx) > 40) go(index - Math.sign(dx));
    });
  };
  return (
    <div
      ref={row} className="lock-who" role="radiogroup" aria-label="Who is it?" onPointerDown={pull}
      onKeyDown={(e) => {
        const by = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[e.key];
        if (!by) return;
        e.preventDefault();
        const buttons = [...row.current!.querySelectorAll<HTMLElement>('button')];
        // While locked an arrow only looks. Enter or Space chooses.
        const to = ((locked ? buttons.indexOf(document.activeElement as HTMLElement) : index) + by + all) % all;
        if (!locked) go(to);
        buttons[to]!.focus();
      }}
    >
      {people.map((p, i) => (
        <button
          key={p.id} type="button" role="radio" aria-label={p.name} aria-checked={p.id === id} tabIndex={p.id === id ? 0 : -1} onClick={() => go(i)}
          style={{ '--at': ((i - index + half + all) % all) - half, '--hue': accents[p.accent].light[0] } as CSSProperties}
        >
          <i className="avatar">{p.code ? p.name[0] : <UserRound size={34} strokeWidth={1.6} />}</i><strong>{p.name}</strong>
        </button>
      ))}
    </div>
  );
}

const KEYS = ['1', '2', '3', '4', '5', '6', '7', '8', '9'];

/**
 * Login and lock are one place, before and during a session. With fingers the front is pushed up, and a sheet of glass rises with the
 * passcode. With a pointer everything is on one screen, and there is a field for a password.
 */
export function Entrance({ locked, falls, scheme, pad, enter }: { locked: boolean; /** It comes down over an open session. */ falls: boolean; scheme: 'light' | 'dark'; pad: boolean; enter: () => void }) {
  const chosen = useInject(People);
  const session = useInject(Session);
  const desk = useInject(Desk);
  const settings = useInject(Settings);
  const prefs = useDeltaValue(settings.prefs);
  const unread = useDeltaValue(useInject(Notices).list).filter((n) => !n.read).length;
  const id = useDeltaValue(chosen.current);
  const person = personOf(id);
  const box = useRef<HTMLElement>(null);
  const sheet = useRef<HTMLDivElement>(null);
  const entry = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const [open, setOpen] = useState(false);
  const [value, show] = useState('');
  const [wrong, setWrong] = useState(false);
  const [right, setRight] = useState(false);
  const [plain, setPlain] = useState(false);
  /** Keys can come faster than React draws. */
  const typed = useRef('');
  const timer = useRef(0);
  /** The code was right. From here on nothing that is pressed may stop the way in. */
  const accepted = useRef(false);
  /** A note was asked for on the front. It opens once somebody is in. */
  const note = useRef(false);
  const since = useRef(performance.now());
  useLens(sheet, pad ? { bevel: 30, strength: 60 } : null);

  const set = (next: string) => { typed.current = next; show(next); };
  const after = (run: () => void, ms: number) => { clearTimeout(timer.current); timer.current = window.setTimeout(run, moves(box.current!) ? ms : 0); };
  /** Forgets what was typed. */
  const clear = () => { clearTimeout(timer.current); set(''); setWrong(false); };
  // Another person, or the end of the session behind it, starts from nothing.
  useEffect(() => { clear(); setRight(false); accepted.current = false; note.current = false; return () => clearTimeout(timer.current); }, [id, locked]);
  // So does the other way to type, unless somebody is already on the way in.
  useEffect(() => { if (!accepted.current) clear(); }, [pad]);
  useLayoutEffect(() => {
    if (falls) play(box.current!, [{ translate: '0 -100%', borderRadius: '0 0 56px 56px' }, { translate: '0 0', borderRadius: '0' }], 520, ease.move);
  }, []);
  useEffect(() => {
    const at = document.activeElement;
    // Somebody who steps through the people with the keyboard stays among them.
    if (at?.matches('.lock-who :focus-visible')) return;
    if (!pad) (field.current ?? box.current!).focus({ preventScroll: true });
    // The button that had the focus may be gone.
    else if (!box.current!.contains(at)) box.current!.focus({ preventScroll: true });
  }, [pad, id, locked]);

  const pass = () => {
    if (accepted.current) return;
    accepted.current = true;
    setRight(true);
    after(() => {
      box.current!.dataset.lift = '';
      enter();
      if (note.current) desk.open('editor');
    }, person.code ? 300 : 0);
  };
  const check = () => {
    if (typed.current === person.code) return pass();
    setWrong(true);
    field.current?.select(); // the next key replaces it
    if (moves(box.current!)) entry.current?.animate([0, -11, 10, -7, 5, -2, 0].map((x) => ({ translate: `${x}px 0` })), 420);
    after(() => set(''), 420);
  };
  const press = (key: string) => {
    if (accepted.current || typed.current.length >= DEMO_CODE.length) return;
    setWrong(false);
    set(typed.current + key);
    if (typed.current.length === DEMO_CODE.length) check();
  };
  /** A key that somebody pressed. It ends what was wrong. */
  const hit = (key: string) => { if (accepted.current) return; clearTimeout(timer.current); if (wrong) set(''); press(key); };
  const back = () => { if (accepted.current) return; note.current = false; clear(); setOpen(false); box.current!.focus({ preventScroll: true }); };
  const forward = () => { setOpen(true); box.current!.focus({ preventScroll: true }); };
  const choose = (to: PersonId) => {
    if (accepted.current) return;
    // Nobody gets into a session that is not theirs: it ends first, and asks about unsaved work.
    // After a Cancel the focus is back where it was, and Enter must not ask again.
    if (locked) { field.current?.focus({ preventScroll: true }); end('logout', to); } else chosen.choose(to);
  };
  const end = (then: Ending, to?: PersonId) => { if (!accepted.current) session.end(then, to); };

  /** Follows the finger from the front to the sheet, and back down. */
  const pull = (down: PointerEvent<HTMLElement>) => {
    const el = down.currentTarget;
    if (!pad || accepted.current || down.button !== 0 || (down.target as Element).closest('.lock-keys')) return;
    const { scale, height } = stageOf(el);
    let aside: boolean | undefined;
    let moved = false;
    let to = open;
    track(down.nativeEvent, (e) => {
      const up = (down.clientY - e.clientY) / scale;
      aside ??= sideways(down, e, scale);
      if (aside !== false) return;
      moved = true;
      el.dataset.pulling = '';
      el.style.setProperty('--pull', String(Math.max(0, Math.min(1, +open + (up * 1.25) / height))));
      const quick = Math.abs(up) / Math.max(1, e.timeStamp - down.timeStamp) > 0.5;
      to = (open ? up < -110 || (quick && up < -30) : up > 110 || (quick && up > 30)) ? !open : open;
    }, (_, cancelled) => {
      if (!moved) return;
      swallowClick();
      // Where it goes has to be known before it is let go, or it would start back first.
      flushSync(() => { if (!cancelled && to !== open) { if (to) forward(); else back(); } });
      delete el.dataset.pulling;
      el.style.removeProperty('--pull');
    });
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    // Typing always means the password, wherever the focus went. Space also presses a button.
    if (!pad) { if (e.key.length === 1 && e.key !== ' ' && e.target !== field.current) field.current?.focus(); return; }
    if (/^\d$/.test(e.key) && person.code) { if (!open) forward(); hit(e.key); }
    else if (e.key === 'Backspace' && open && !accepted.current) set(typed.current.slice(0, -1));
    else if (e.key === 'Escape' && open) back();
    else return;
    e.preventDefault();
  };

  const go = !person.code && <button type="button" className="entrance-go" data-first={!pad || open || undefined} onClick={pass}>{locked ? 'Unlock' : `Log in as ${person.name}`}</button>;
  const help = person.code && <p className="lock-help" role={wrong ? 'alert' : undefined} data-wrong={wrong || undefined}>{wrong && `Wrong ${pad ? 'passcode' : 'password'}. `}Hint: {DEMO_CODE}</p>;
  const quiet = <button type="button" className="lock-act" aria-pressed={prefs.quiet} aria-label="Do not disturb" onClick={() => settings.patch({ quiet: !prefs.quiet })}>{prefs.quiet ? <BellOff size={21} /> : <Bell size={21} />}</button>;
  const write = <button type="button" className="lock-act" aria-label="New note" onClick={() => { note.current = true; if (pad) forward(); else if (person.code) field.current!.focus(); else pass(); }}><SquarePen size={21} /></button>;
  const ends = (
    <div className="screen-foot">
      {locked && <button type="button" onClick={() => end('logout')}><LogOut size={16} />Log out</button>}
      {/* Skip was here a moment ago, so a press meant for it that comes late does nothing. */}
      <button type="button" onClick={(e) => { if (!e.detail || performance.now() - since.current > 500) end('shutdown'); }}><Power size={16} />Shut down</button>
    </div>
  );

  return (
    <Screen
      kind="entrance" ref={box} label={locked ? 'Locked' : 'Log in'} onPointerDown={pull} onKeyDown={onKeyDown}
      data-open={(pad ? open : value !== '' || right) || undefined} data-pad={pad || undefined} data-right={right || undefined}
    >
      {prefs.wallpaper === 'dawn' && <Wallpaper scheme={scheme} />}
      <div className="lock-front" inert={pad && open}>
        <Clock />
        <Cards />
        {/* How many, never what they say. */}
        {locked && unread > 0 && <p className="lock-card lock-notices" role="status"><Bell size={15} />{unread === 1 ? '1 notification' : `${unread} notifications`}</p>}
        {pad && (
          <div className="lock-acts">
            {quiet}
            <button type="button" className="lock-hint" data-first={!open || undefined} onClick={forward}><i />{`Swipe up to ${locked ? 'unlock' : 'log in'}`}</button>
            {write}
          </div>
        )}
      </div>
      {pad ? (
        <div className="lock-sheet" ref={sheet} inert={!open}>
          <div className="lock-id">
            <Who id={id} locked={locked} choose={choose} />
            {person.code && (
              <div className="lock-dots" ref={entry} role="img" aria-label={`${value.length} of ${DEMO_CODE.length} digits entered`} data-wrong={wrong || undefined}>
                {[...DEMO_CODE].map((_, i) => <i key={i} data-on={i < value.length || undefined} style={{ '--i': i } as CSSProperties} />)}
              </div>
            )}
            {help}
            {go}
          </div>
          <div className="lock-keys">
            {person.code && KEYS.map((key) => <button key={key} type="button" onClick={() => hit(key)}>{key}</button>)}
            <button type="button" className="lock-plain" aria-label="Back" onClick={back}><ChevronDown size={26} /></button>
            {person.code && <button type="button" onClick={() => hit('0')}>0</button>}
            {person.code && <button type="button" className="lock-plain" aria-label="Delete" disabled={!value} onClick={() => { if (!accepted.current) set(typed.current.slice(0, -1)); }}><Delete size={24} /></button>}
          </div>
          {ends}
        </div>
      ) : (
        <div className="lock-desk">
          <div className="lock-id">
            <Who id={id} locked={locked} choose={choose} />
            {person.code && (
              <form className="lock-field" ref={entry as never} data-wrong={wrong || undefined} onSubmit={(e) => { e.preventDefault(); if (value && !accepted.current) check(); }}>
                {/* Not a password field: the browser would offer to keep or fill in a real one. */}
                <input
                  ref={field} type="text" inputMode="numeric" aria-label="Password" placeholder="Password" autoComplete="off" autoCapitalize="none" spellCheck={false} data-1p-ignore data-lpignore="true" maxLength={32}
                  data-plain={plain || undefined} aria-invalid={wrong} value={value} readOnly={right} onChange={(e) => { clearTimeout(timer.current); setWrong(false); set(e.target.value); }}
                />
                {value && <button type="button" aria-label={plain ? 'Hide password' : 'Show password'} onClick={() => { setPlain(!plain); field.current!.focus(); }}>{plain ? <EyeOff size={16} /> : <Eye size={16} />}</button>}
                <button type="submit" className="lock-go" aria-label={locked ? 'Unlock' : 'Log in'} disabled={!value}><ArrowRight size={17} /></button>
              </form>
            )}
            {help}
            {go}
          </div>
          <div className="lock-row">{quiet}{ends}{write}</div>
        </div>
      )}
    </Screen>
  );
}
