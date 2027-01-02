import { expect, test } from 'bun:test';
import { type Command, next, type SessionState } from '../src/core/session.ts';
import { add, MAX_SPACES, nameProblem, neighbour, shift, type Space } from '../src/core/spaces.ts';
import { spread } from '../src/core/wm.ts';
import { createHost } from '../src/platform/host.ts';
import { Notices } from '../src/platform/notices.ts';
import { People } from '../src/platform/people.ts';
import { Runtime } from '../src/platform/runtime.ts';
import { Settings } from '../src/platform/settings.ts';
import { Spaces } from '../src/platform/spaces.ts';
import { Desk } from '../src/shell/desk.ts';
import { Session } from '../src/shell/session.ts';
import { EditorState } from '../src/apps/editor/Editor.tsx';

const states: SessionState[] = ['off', 'booting', 'login', 'active', 'locked', 'sleeping', 'restarting', 'stopping', 'recovery'];
const commands: Command[] = ['power-on', 'ready', 'fail', 'enter', 'lock', 'unlock', 'sleep', 'wake', 'logout', 'restart', 'shutdown'];

test('every allowed transition is one of the design, and everything else is refused', () => {
  const found = states.flatMap((s) => commands.flatMap((c) => { const to = next(s, c); return to ? [`${s} ${c} ${to}`] : []; }));
  expect(found.sort()).toEqual([
    'off power-on booting', 'booting ready login', 'booting fail recovery', 'login enter active', 'login shutdown stopping',
    'active lock locked', 'active sleep sleeping', 'active logout login', 'active restart restarting', 'active shutdown stopping',
    'locked unlock active', 'locked logout login', 'locked shutdown stopping', 'sleeping wake locked',
    'restarting ready booting', 'stopping ready off', 'recovery power-on booting', 'recovery shutdown off',
  ].sort());
});

const login = () => {
  const host = createHost({ providers: [Runtime, Desk, Notices, Session] });
  for (const c of ['power-on', 'ready', 'enter'] as const) expect(host.power.send(c).ok).toBe(true);
  const boot = host.boot.peek()!.injector;
  return { host, state: () => host.power.state.peek(), desk: boot.get(Desk), session: boot.get(Session), spaces: boot.get(Spaces) };
};

test('a refused command says so and changes nothing, and a failed start can be tried again', () => {
  const { host, state } = login();
  expect(host.power.send('unlock')).toEqual({ ok: false, command: 'unlock', from: 'active' });
  expect(state()).toBe('active');
  host.failNext();
  host.power.send('restart');
  host.power.send('ready');
  expect([state(), host.boot.peek()]).toEqual(['recovery', null]);
  host.power.send('power-on');
  expect(state()).toBe('booting');
  expect(host.boot.peek()).not.toBeNull();
});

test('unsaved work: cancel and a failed save keep everything, saving and discarding go on', async () => {
  const { state, desk, session } = login();
  const edit = (text: string) => { desk.open('editor'); desk.injector('editor')!.get(EditorState).text.set(text); };
  desk.open('files');
  edit('draft');
  for (const how of ['close', 'logout', 'restart', 'shutdown'] as const) {
    if (how === 'close') session.close('editor'); else session.end(how);
    expect(session.question.peek()?.unsaved).toEqual(['editor']);
    session.cancel();
    expect([state(), desk.order.peek().join(), session.question.peek()]).toEqual(['active', 'files,editor', null]);
  }
  // A save that fails.
  const work = desk.unsaved('editor')!;
  const save = work.save;
  work.save = async () => { throw new Error('disk full'); };
  session.end('logout');
  await session.save();
  expect([state(), session.question.peek()?.failed, desk.order.peek().length]).toEqual(['active', true, 2]);
  work.save = save;
  await session.save();
  expect([state(), desk.order.peek().length]).toEqual(['login', 0]);
});

test('a saved note outlives a restart, a discarded one does not', async () => {
  const { host, desk, session } = login();
  desk.open('editor');
  desk.injector('editor')!.get(EditorState).text.set('kept');
  session.end('restart');
  await session.save();
  for (const c of ['ready', 'ready', 'enter'] as const) expect(host.power.send(c).ok).toBe(true);
  const boot = host.boot.peek()!.injector;
  const text = () => { boot.get(Desk).open('editor'); return boot.get(Desk).injector('editor')!.get(EditorState).text; };
  expect(text().peek()).toBe('kept');
  text().set('thrown away');
  boot.get(Session).close('editor');
  boot.get(Session).discard();
  expect(text().peek()).toBe('kept');
});

test('people: each keeps their own things, the device is shared, and a switch waits for unsaved work', async () => {
  const { host, state, desk, session } = login();
  const [people, settings] = [host.root.get(People), host.root.get(Settings)];
  settings.patch({ mode: 'dark', volume: 10 });
  desk.open('editor');
  desk.injector('editor')!.get(EditorState).text.set('of Mira');
  session.end('logout', 'noor');
  session.cancel();
  expect([state(), people.current.peek()]).toEqual(['active', 'mira']);
  session.end('logout', 'noor');
  await session.save();
  const { mode, volume, accent } = settings.prefs.peek();
  expect([state(), people.current.peek(), mode, volume, accent]).toEqual(['login', 'noor', 'system', 10, 'garnet']);
  host.power.send('enter');
  desk.open('editor');
  expect(desk.injector('editor')!.get(EditorState).text.peek()).toBe('');
  session.end('logout', 'mira');
  expect([settings.prefs.peek().mode, settings.prefs.peek().accent]).toEqual(['dark', 'glacier']);
});

test('workspaces: windows move without closing, each keeps its own front window, and removing one moves its windows', () => {
  const { desk, spaces } = login();
  const [a, b] = [spaces.list.peek()[0]!.id, spaces.add()!.id];
  for (const id of ['files', 'settings', 'terminal'] as const) desk.open(id);
  const running = desk.injector('settings');
  desk.move('settings', b);
  expect(desk.order.peek().at(-1)).toBe('terminal');
  expect(desk.injector('settings')).toBe(running!);
  desk.go(b);
  expect(desk.order.peek().at(-1)).toBe('settings');
  desk.open('monitor');
  desk.minimise('monitor');
  desk.go(a);
  expect(desk.order.peek().at(-1)).toBe('terminal');
  desk.open('settings'); // running elsewhere: go there
  expect(desk.space.peek()).toBe(b);
  desk.removeSpace(b, a);
  expect([desk.space.peek(), spaces.list.peek().length, desk.order.peek().every((id) => desk.windows.peek()[id]!.space === a)]).toEqual([a, 1, true]);
  spaces.remove(a);
  expect(spaces.list.peek()).toHaveLength(1);
});

test('workspace names, order and limit', () => {
  let all: readonly Space[] = [];
  for (let i = 0; i < 12; i++) all = add(all);
  expect(all).toHaveLength(MAX_SPACES);
  expect(add(all.filter((s) => s.id !== 2)).at(-1)!.name).toBe('Workspace 2');
  expect([nameProblem(all, 1, '  '), nameProblem(all, 1, 'x'.repeat(25)), nameProblem(all, 1, ' workspace 3 ')].every(Boolean)).toBe(true);
  expect(nameProblem(all, 3, 'Workspace 3')).toBeUndefined();
  expect(shift(all, 1, -1)).toBe(all);
  expect(shift(all, 1, 1).slice(0, 2).map((s) => s.id)).toEqual([2, 1]);
  expect([neighbour(all, 1)!.id, neighbour(all, 5)!.id]).toEqual([2, 4]);
});

test('overview cards stay inside their area and never overlap', () => {
  for (const area of [{ x: 8, y: 180, width: 1424, height: 620 }, { x: 16, y: 90, width: 358, height: 660 }, { x: 60, y: 40, width: 720, height: 280 }])
    for (let n = 1; n <= 8; n++) {
      const cards = spread(Array.from({ length: n }, (_, i) => (i % 2 ? { width: 390, height: 844 } : { width: 920, height: 600 })), area);
      expect(cards).toHaveLength(n);
      cards.forEach((c, i) => {
        expect(c.x >= area.x - 0.5 && c.x + c.width <= area.x + area.width + 0.5 && c.y >= area.y - 0.5 && c.y + c.height + 44 <= area.y + area.height + 0.5).toBe(true);
        for (const o of cards.slice(i + 1)) expect(c.x + c.width <= o.x || o.x + o.width <= c.x || c.y + c.height <= o.y || o.y + o.height <= c.y).toBe(true);
      });
    }
});
