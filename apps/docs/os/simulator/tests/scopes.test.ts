import { expect, test } from 'bun:test';
import { effect, signal } from '@joinbud/delta';
import { onDispose, service } from '@joinbud/di';
import { createHost } from '../src/platform/host.ts';
import { Runtime } from '../src/platform/runtime.ts';

test('effects run in root, boot and app scopes; restart clears volatile state in order', async () => {
  const tick = signal(0);
  const seen: string[] = [];
  const probe = (name: string) =>
    service(() => {
      effect(() => void seen.push(`${name}:${tick()}`));
      onDispose(() => seen.push(`${name}:disposed`));
      return { state: signal(0) };
    }, { name });
  const [R, B, A] = [probe('root'), probe('boot'), probe('app')] as const;
  // A 'root' service is what storage and settings use.
  const Root = { ...R, providedIn: 'root' as const };

  const host = createHost({
    providers: [Runtime, B],
    eager: (boot) => {
      boot.get(Root);
      boot.get(B).state.set(7);
      boot.get(Runtime).launch('probe', [A]);
    },
  });
  host.power.send('power-on');
  const first = host.boot.peek()!.injector;
  const id = first.get(Runtime).ids.peek()[0]!;
  first.get(Runtime).injector(id)!.get(A);
  await Bun.sleep(0);
  expect(seen).toEqual(expect.arrayContaining(['root:0', 'boot:0', 'app:0']));

  seen.length = 0;
  host.power.send('ready');
  host.power.send('shutdown');
  expect(seen).toEqual(['app:disposed', 'boot:disposed']);

  host.power.send('ready');
  host.power.send('power-on');
  const second = host.boot.peek()!.injector;
  expect(second).not.toBe(first);
  expect(second.get(Runtime).ids.peek()).toHaveLength(1);
  expect(second.get(Root)).toBe(host.root.get(Root));
});
