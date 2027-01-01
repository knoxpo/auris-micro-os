import { useState } from 'react';
import { rounds } from '@/lib/reference';
import { Range, Result } from '@/components/kit';

const end = 640;
const rows = [
  { until: false, name: 'sleep', note: 'Waits 100 ms after the work' },
  { until: true, name: 'sleep_until', note: 'Waits for the next full 100 ms' },
];

export default function SteadyPace() {
  const [work, setWork] = useState(30);
  const last = (until: boolean) => rounds(work, until)[4];
  return (
    <div className="grid gap-4">
      {rows.map(({ until, name, note }) => (
        <div key={name}>
          <p className="text-sm">
            <code>{name}</code> <span className="text-fd-muted-foreground">{note}</span>
          </p>
          <div className="au-pace" aria-hidden="true">
            {[0, 100, 200, 300, 400, 500, 600].map((at) => (
              <i key={at} style={{ left: `${(at / end) * 100}%` }} />
            ))}
            {rounds(work, until).map((at, index) => (
              <b key={index} style={{ left: `${(at / end) * 100}%`, width: `${(work / end) * 100}%` }} />
            ))}
          </div>
        </div>
      ))}
      <Range
        label="Time that the work takes"
        value={work}
        min={5}
        max={50}
        step={5}
        format={(value) => `${value} ms`}
        onChange={setWork}
      />
      <Result
        title={
          <>
            The fifth round begins at {last(false)} ms with sleep, and at {last(true)} ms with sleep_until.
          </>
        }
      />
    </div>
  );
}
