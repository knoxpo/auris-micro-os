import { type ReadonlySignal, signal } from '@joinbud/delta';
import { createInjector, type Injector, type Provider, token } from '@joinbud/di';
import { type Command, next, type SessionState } from '../core/session.ts';

/** The boot injector itself, so boot services can create app scopes. JoinBud has no built-in token for it. */
export const BootInjector = token<Injector>('BootInjector');

export type Sent = { ok: true } | { ok: false; command: Command; from: SessionState };
export interface Power {
  state: ReadonlySignal<SessionState>;
  /** The only way to change the state. Refuses what the state does not allow. Settle unsaved work first: see shell/session.ts. */
  send: (command: Command) => Sent;
}
export const Power = token<Power>('Power');

export interface Boot {
  id: number;
  injector: Injector;
}

export interface HostOptions {
  /** Boot-lifetime services. Never `providedIn: 'root'`: those would survive a restart. */
  providers: readonly Provider[];
  /** Services that must run even if no component injects them. */
  eager?: (boot: Injector) => void;
  /** Runs at each login, before the shell appears. */
  enter?: (boot: Injector) => void;
  /** Runs a change and unmounts what depended on it before returning (flushSync in the browser). */
  flush?: (change: () => void) => void;
}

/** Owns the page-lifetime injector, the power state and the current virtual boot. React only receives these, never disposes them. */
export function createHost({ providers, eager, enter, flush = (change) => change() }: HostOptions) {
  const boot = signal<Boot | null>(null);
  const state = signal<SessionState>('off');
  /** Why the last start failed. */
  const problem = signal('');
  let epoch = 0;
  let breakNext = false;

  function start() {
    let injector: Injector | undefined;
    try {
      const created: Injector = (injector = root.createChild({
        providers: [{ provide: BootInjector, useFactory: () => created }, ...providers] as readonly Provider[],
      }));
      // Injectors start inactive and activation never cascades. Startup work must run after
      // activate() returns: creating scopes during activation throws.
      created.activate();
      if (breakNext) { breakNext = false; throw new Error('This start was told to fail from the simulation options.'); }
      eager?.(created);
      boot.set({ id: ++epoch, injector: created });
    } catch (error) {
      injector?.dispose();
      problem.set(error instanceof Error ? error.message : String(error));
      power.send('fail');
    }
  }
  const power: Power = {
    state: state.asReadonly(),
    send(command) {
      const from = state.peek();
      const to = next(from, command);
      if (!to) return { ok: false, command, from };
      const current = boot.peek();
      if (command === 'enter') enter?.(current!.injector);
      if (current && (to === 'restarting' || to === 'stopping')) {
        // Unmount first, then dispose: a mounted reader of a disposed collection throws.
        flush(() => { state.set(to); boot.set(null); });
        current.injector.dispose();
      } else state.set(to);
      if (to === 'booting') start();
      return { ok: true };
    },
  };
  const root = createInjector({ providers: [{ provide: Power, useValue: power }] });
  root.activate();

  return {
    root, power,
    boot: boot.asReadonly(), problem: problem.asReadonly(),
    /** For showing the recovery screen. */
    failNext() { breakNext = true; },
  };
}
export type Host = ReturnType<typeof createHost>;
