import { useState } from 'react';
import { buttonEvents } from '@/lib/reference';
import { Range, Result } from '@/components/kit';

const end = 1700;
const at = (ms: number) => `${(ms / end) * 100}%`;

export default function ButtonEvents() {
  const [held, setHeld] = useState(400);
  const events = buttonEvents(held);
  return (
    <div className="grid gap-4">
      <div className="au-press" aria-hidden="true">
        <b style={{ width: at(held) }} />
        {events.map(({ at: time, name }) => (
          <i key={name} data-name={name} style={{ left: at(time) }} />
        ))}
      </div>
      <Range
        label="How long the button is held"
        value={held}
        min={10}
        max={1500}
        step={10}
        format={(value) => `${value} ms`}
        onChange={setHeld}
      />
      <Result
        title={
          <>
            {events.length
          ? events.map(({ at: time, name }) => `${name} at ${time} ms`).join(', ')
          : 'Nothing. It was shorter than debounce_ms, so it counts as the bouncing of a contact.'}
          </>
        }
      />
    </div>
  );
}
