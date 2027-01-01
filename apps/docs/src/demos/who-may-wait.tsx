import { useState } from 'react';
import { Badge, Choice, Panel, Result } from '@/components/kit';

const calls = [
  { name: 'READY.acquire(cx, Deadline::NEVER)', proof: 'ThreadCx', why: 'It may wait.' },
  { name: 'cx.sleep(Duration::from_millis(5))', proof: 'ThreadCx', why: 'It waits.' },
  { name: 'READY.release(cx)', proof: 'ThreadCx', why: 'It may switch to the thread that it wakes, before it returns.' },
  { name: 'READY.release_from_isr(cx)', proof: 'IsrCx', why: 'It only wakes. The switch comes when the handler ends.' },
  { name: 'READY.try_acquire()', proof: undefined, why: 'It never waits, so it needs no pass.' },
] as const;

export default function WhoMayWait() {
  const [cx, setCx] = useState<'ThreadCx' | 'IsrCx'>('ThreadCx');
  const works = calls.filter(({ proof }) => !proof || proof === cx).length;
  return (
    <div className="grid gap-3">
      <Choice
        label="Where the code runs"
        options={[['ThreadCx', 'In a thread, cx is a &ThreadCx'], ['IsrCx', 'In an interrupt handler, cx is an &IsrCx']]}
        value={cx}
        onChange={setCx}
      />
      <div className="grid gap-2">
        {calls.map(({ name, proof, why }) => {
          const ok = !proof || proof === cx;
          return (
            <Panel
              key={name}
              tone={ok ? 'on' : 'off'}
              title={<code>{name}</code>}
              aside={<Badge tone={ok ? 'on' : 'off'}>{ok ? 'Compiles' : 'Does not compile'}</Badge>}
              note={why}
            />
          );
        })}
      </div>
      <Result
        title={
          <>
            {works} of {calls.length} calls compile with {cx === 'ThreadCx' ? 'a ThreadCx' : 'an IsrCx'}.
          </>
        }
      />
    </div>
  );
}
