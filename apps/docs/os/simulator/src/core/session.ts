/** The states of the machine and the ways between them. `restarting` and `stopping` last only as long as their screen. */
export type SessionState = 'off' | 'booting' | 'login' | 'active' | 'locked' | 'sleeping' | 'restarting' | 'stopping' | 'recovery';
export type Command = 'power-on' | 'ready' | 'fail' | 'enter' | 'lock' | 'unlock' | 'sleep' | 'wake' | 'logout' | 'restart' | 'shutdown';

const allowed: Record<SessionState, Partial<Record<Command, SessionState>>> = {
  off: { 'power-on': 'booting' },
  booting: { ready: 'login', fail: 'recovery' },
  login: { enter: 'active', shutdown: 'stopping' },
  active: { lock: 'locked', sleep: 'sleeping', logout: 'login', restart: 'restarting', shutdown: 'stopping' },
  locked: { unlock: 'active', logout: 'login', shutdown: 'stopping' },
  sleeping: { wake: 'locked' },
  restarting: { ready: 'booting' },
  stopping: { ready: 'off' },
  recovery: { 'power-on': 'booting', shutdown: 'off' },
};
/** Where a command leads, or undefined if it means nothing in this state. */
export const next = (from: SessionState, command: Command): SessionState | undefined => allowed[from][command];
