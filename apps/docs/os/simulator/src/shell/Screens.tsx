import { useDeltaValue } from '@joinbud/delta-react';
import { useInject } from '@joinbud/react';
import { LogOut, Power as PowerIcon, RotateCcw } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { catalog } from '../apps/catalog.tsx';
import type { Host } from '../platform/host.ts';
import { Settings } from '../platform/settings.ts';
import { Button, Dialog } from '../prism/components.tsx';
import { AurisMark } from '../prism/icons.tsx';
import { moves } from '../prism/motion.ts';
import { Entrance } from './Entrance.tsx';
import { Screen } from './Screen.tsx';
import { type Ending, Session } from './session.ts';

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
    const onKey = (e: KeyboardEvent) => {
      if (e.repeat) return;
      // The key only wakes. Without this it would also be typed into the password that appears.
      if (!e.metaKey && !e.ctrlKey && !e.altKey) e.preventDefault();
      wake();
    };
    addEventListener('keydown', onKey);
    return () => removeEventListener('keydown', onKey);
  }, []);
  return <Screen kind="sleeping" label="Asleep"><button type="button" data-first onClick={wake}>Press anywhere to wake</button></Screen>;
}

/** Everything that is not the shell. Rendered over it, so a locked session stays exactly as it was. */
export function Screens({ host, scheme, pad }: { host: Host; scheme: 'light' | 'dark'; /** For fingers: a passcode on a sheet of glass, not a field to type in. */ pad: boolean }) {
  const state = useDeltaValue(host.power.state);
  const was = useRef(state);
  useEffect(() => { was.current = state; }, [state]);
  const { send } = host.power;
  switch (state) {
    case 'off': return <PowerOff key={state} on={() => send('power-on')} />;
    case 'booting': return <Starting key={state} ready={() => send('ready')} />;
    case 'recovery': return <Recovery key={state} host={host} />;
    // One screen for both, so that choosing somebody else on a locked screen goes on where it was.
    case 'login': case 'locked': return <Entrance key="entrance" locked={state === 'locked'} falls={was.current === 'active'} scheme={scheme} pad={pad} enter={() => send(state === 'locked' ? 'unlock' : 'enter')} />;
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
