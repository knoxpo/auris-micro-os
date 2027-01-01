import { useState } from 'react';
import { columns, play, threads, wants } from '@/lib/inheritance';

const width = 480 / columns;

/** The stretches of steps in which `is` holds, as [from, length]. */
function stretches(steps: unknown[], is: unknown): Array<[from: number, length: number]> {
  const found: Array<[number, number]> = [];
  steps.forEach((step, i) => {
    if (step !== is) return;
    if (i > 0 && steps[i - 1] === is) found[found.length - 1][1]++;
    else found.push([i, 1]);
  });
  return found;
}

/** An urgent thread needs what a less urgent one holds. The reader sees what a third one does to it. */
export default function PriorityInheritance() {
  const [inherits, setInherits] = useState(true);
  const [work, setWork] = useState(14);
  const { ran, held, waited } = play(inherits, work);
  return (
    <div className="au-dark au-scheduler">
      <p className="au-dark-title">
        <span>Three threads, one mutex</span>
      </p>
      <svg
        viewBox="0 0 480 204"
        role="img"
        aria-label={`log holds the mutex that pump needs. pump waits ${waited} milliseconds for it.`}
      >
        {threads.map(({ name, priority }, row) => (
          <g key={name} transform={`translate(0 ${row * 68})`} data-thread={name}>
            <text x="0" y="14">
              {name}
            </text>
            <text x="480" y="14" textAnchor="end" className="faint">
              {name === 'log' && inherits ? 'priority 5, and 20 while pump waits' : `priority ${priority}`}
            </text>
            <rect y="24" width="480" height="28" rx="6" className="rail" />
            {stretches(ran, name).map(([from, length]) => (
              <rect key={from} x={from * width} y="24" width={length * width} height="28" />
            ))}
            {stretches(held, name).map(([from, length]) => (
              <rect key={from} x={from * width} y="55" width={length * width} height="4" className="held" />
            ))}
            {name === 'pump' && (
              <rect x={wants * width} y="25" width={waited * width} height="26" rx="4" className="waits" />
            )}
          </g>
        ))}
      </svg>
      <ul className="au-inherit-key" aria-hidden="true">
        <li data-kind="held">holds the mutex</li>
        <li data-kind="waits">waits for it</li>
      </ul>
      <div className="au-choices" data-count="2" role="group" aria-label="Priority inheritance">
        <button type="button" aria-pressed={inherits} onClick={() => setInherits(true)}>
          With inheritance
        </button>
        <button type="button" aria-pressed={!inherits} onClick={() => setInherits(false)}>
          Without it
        </button>
      </div>
      <label className="au-inherit-work">
        <span>
          Work for the sensor <output>{work} ms</output>
        </span>
        <input
          type="range"
          min={2}
          max={24}
          value={work}
          aria-valuetext={`${work} milliseconds`}
          onChange={(event) => setWork(event.target.valueAsNumber)}
        />
      </label>
      <p className="au-inherit-result" role="status">
        <strong>The pump waits {waited} ms.</strong>{' '}
        {inherits
          ? 'log runs at the priority of the pump until it unlocks. The work of the sensor makes no difference.'
          : 'The sensor runs before log, so the pump waits for both. Auris does not work like this.'}
      </p>
      <p className="faint">Simplified, with made-up times.</p>
    </div>
  );
}
