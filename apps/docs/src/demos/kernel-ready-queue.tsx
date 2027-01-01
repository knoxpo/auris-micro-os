import { useState } from 'react';
import { Action, Badge, Panel, Result } from '@/components/kit';

/*
 * The rules of `crates/kernel/src/sched.rs`: every thread that can run is in the list of its
 * priority, the running one included. The first thread of the highest list that is not empty runs.
 */
const threads = [
  { name: 'pump', level: 20 },
  { name: 'sensor', level: 10 },
  { name: 'screen', level: 10 },
  { name: 'log', level: 5 },
] as const;
type Name = (typeof threads)[number]['name'] | 'idle';

const levels = [...new Set(threads.map((thread) => thread.level)), 0];
const levelOf = (name: Name) => threads.find((thread) => thread.name === name)?.level ?? 0;

/** The threads that can run, in the order in which each list has them. */
type Ready = Name[];
const listOf = (ready: Ready, level: number) => ready.filter((name) => levelOf(name) === level);
const running = (ready: Ready) =>
  levels.map((level) => listOf(ready, level)[0]).find((name) => name !== undefined) ?? 'idle';
const toEnd = (ready: Ready, name: Name) => [...ready.filter((other) => other !== name), name];

const first: Ready = ['idle', 'sensor', 'screen', 'log'];

export default function KernelReadyQueue() {
  const [ready, setReady] = useState(first);
  const [why, setWhy] = useState(
    'sensor and screen share the highest priority in use. sensor came first, so it runs.',
  );
  const now = running(ready);
  const hasPeer = listOf(ready, levelOf(now)).length > 1;

  const change = (next: Ready, reason: (next: Name) => string) => {
    setReady(next);
    setWhy(reason(running(next)));
  };
  const wake = (name: Name) =>
    change(toEnd(ready, name), (next) => {
      if (next === name) return `${name} is more urgent than ${now}, so it runs at once.`;
      return levelOf(name) === levelOf(now)
        ? `${name} has the same priority as ${now}, so it waits for its turn at the end of the list.`
        : `${name} is less urgent than ${now}, so it has to wait.`;
    });
  const block = () =>
    change(
      ready.filter((name) => name !== now),
      (next) => `${now} waits for something and leaves its list. ${next} is first now.`,
    );
  const endTurn = () =>
    change(toEnd(ready, now), (next) =>
      `${now} has used its turn of 10 ms and goes to the end of its list. ${next} runs.`);

  return (
    <div className="grid gap-3">
      <div className="grid gap-2">
        {levels.map((level) => {
          const list = listOf(ready, level);
          return (
            <Panel
              key={level}
              tone={levelOf(now) === level ? 'accent' : 'idle'}
              dim={list.length === 0}
              title={level === 0 ? 'Priority 0, only for idle' : `Priority ${level}`}
              aside={
                <span className="flex flex-wrap gap-1.5">
                  {list.map((name) => (
                    <Badge key={name} tone={name === now ? 'on' : 'idle'}>
                      {name === now ? `${name}, running` : name}
                    </Badge>
                  ))}
                  {list.length === 0 && (
                    <span className="text-xs text-fd-muted-foreground">empty</span>
                  )}
                </span>
              }
            />
          );
        })}
      </div>
      <div className="flex flex-wrap gap-2">
        <Action onClick={block} disabled={now === 'idle'}>
          Let {now === 'idle' ? 'it' : now} wait
        </Action>
        <Action onClick={endTurn} disabled={!hasPeer}>
          Let 10 ms pass
        </Action>
        {threads.map(({ name }) => (
          <Action key={name} onClick={() => wake(name)} disabled={ready.includes(name)}>
            Wake {name}
          </Action>
        ))}
      </div>
      <Result title={`${now} runs`} tone="on">
        {why}
      </Result>
    </div>
  );
}
