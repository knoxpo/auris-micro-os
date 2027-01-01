import { useState } from 'react';
import { calls, guard, overrun, usedBy } from '@/lib/reference';
import { Action, Choice, Result } from '@/components/kit';

export default function StackDepth() {
  const [size, setSize] = useState<'1024' | '2048'>('1024');
  const [depth, setDepth] = useState(1);
  const [most, setMost] = useState(1);
  const total = Number(size);
  const broken = overrun(usedBy(depth), total);
  const start = () => {
    setDepth(1);
    setMost(1);
  };
  const percent = (bytes: number) => `${(Math.min(bytes, total) / total) * 100}%`;
  return (
    <div className="grid gap-3">
      <Choice
        label="Size of the stack"
        options={[['1024', '1,024 bytes'], ['2048', '2,048 bytes']]}
        value={size}
        onChange={(value) => {
          setSize(value);
          start();
        }}
      />
      <div className="au-depth" data-broken={broken || undefined}>
        {calls.slice(0, depth).map(({ name, bytes }) => (
          <div key={name} className="au-depth-call" style={{ height: percent(bytes) }}>
            {name} <span>{bytes}</span>
          </div>
        ))}
        <div className="au-depth-most" style={{ top: percent(usedBy(most)) }}>
          most so far
        </div>
        <div className="au-depth-guard" style={{ height: percent(guard) }} />
      </div>
      <div className="flex flex-wrap gap-2">
        <Action
          disabled={broken || depth === calls.length}
          onClick={() => {
            setDepth(depth + 1);
            setMost(Math.max(most, depth + 1));
          }}
        >
          Call a function
        </Action>
        <Action disabled={broken || depth === 1} onClick={() => setDepth(depth - 1)}>
          Return from it
        </Action>
        <Action onClick={start}>Start again</Action>
      </div>
      <Result
        title={
          <>
            {broken
          ? `The last ${guard} bytes were changed. At the next switch, the system stops: thread main has overrun its stack.`
          : `${usedBy(depth)} of ${total} bytes in use. The most so far is ${usedBy(most)}, which info() reports as stack_used.`}
          </>
        }
      />
    </div>
  );
}
