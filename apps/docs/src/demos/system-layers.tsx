import { useEffect, useState } from 'react';
import { Link } from 'react-router';

type State = 'works' | 'branch' | 'started' | 'planned';
interface Layer {
  id: string;
  name: string;
  text: string;
  url?: string;
  /** Its parts, and how far each one is. */
  parts: Array<[name: string, state: State]>;
  /** What connects it to the layer below. */
  bridge?: string;
}

/* From the top down. The states follow docs/roadmap.md, and the bridges follow the code. */
const layers: Layer[] = [
  {
    id: 'program',
    name: 'Your program',
    text: 'The logic of your product: threads, and what they do.',
    url: '/docs/sdk/hello',
    parts: [['Threads', 'works'], ['app!', 'works'], ['Board file', 'branch']],
    bridge: 'One dependency. A program names auris, and nothing below it.',
  },
  {
    id: 'services',
    name: 'Services',
    text: 'Optional parts that a program will be able to ask for. What it does not ask for stays out of the image.',
    url: '/docs/status',
    parts: [['Connect', 'started'], ['OTA transfer', 'planned'], ['Storage', 'planned'], ['Diagnostics', 'planned'], ['Power', 'planned']],
    bridge: 'Not built yet. Today, programs go straight to the auris package.',
  },
  {
    id: 'auris',
    name: 'The auris package',
    text: 'Everything that a program may use, in one place. A new chip changes nothing here.',
    url: '/docs/sdk/package',
    parts: [['app!', 'works'], ['println!', 'works'], ['Board module', 'branch']],
    bridge: 'The same types. auris passes on the threads and primitives of the kernel.',
  },
  {
    id: 'kernel',
    name: 'Kernel',
    text: 'Decides which thread runs, and wakes those that wait. It knows no chip and allocates no memory.',
    url: '/docs/kernel/threads',
    parts: [['Threads', 'works'], ['Time', 'works'], ['Primitives', 'works'], ['Trace', 'works']],
    bridge: 'The port interface: a short list of functions, such as read the clock, set the alarm and switch. This is the only way from the kernel to a chip.',
  },
  {
    id: 'port',
    name: 'ESP32 port',
    text: 'Fills in that list for one chip: how it starts, how it switches threads, and what survives a crash.',
    url: '/docs/esp32/start-up',
    parts: [['Start-up', 'works'], ['Switch', 'works'], ['Interrupts', 'works'], ['Crash records', 'works']],
    bridge: 'Rust functions over the registers of the chip, such as set the alarm or send a byte.',
  },
  {
    id: 'chip',
    name: 'Chip drivers',
    text: 'The registers of the ESP32. The radio driver is the only place where code from Espressif is allowed.',
    url: '/docs/esp32/clock-and-timers',
    parts: [['Clock', 'works'], ['Serial', 'works'], ['Pins', 'works'], ['Flash', 'works'], ['Radio', 'started']],
    bridge: 'A shared layout of the flash, so that the program can confirm itself to the bootloader.',
  },
  {
    id: 'boot',
    name: 'Bootloader',
    text: 'Runs first, checks every byte of the program, and goes back if a new version fails.',
    url: '/docs/ota/slots',
    parts: [['Two slots', 'works'], ['Trial', 'works'], ['Signatures', 'planned']],
    bridge: 'The ROM loads it from a fixed place in flash.',
  },
  {
    id: 'esp32',
    name: 'ESP32',
    text: 'The hardware: revision 3.0 or newer.',
    url: '/docs/boards',
    parts: [['Core 0', 'works'], ['Core 1', 'planned'], ['ROM', 'works'], ['Flash', 'works']],
  },
];
const stateNames: Record<State, string> = {
  works: 'Works',
  branch: 'On a phase branch',
  started: 'In development',
  planned: 'Planned',
};
const at = (id: string) => layers.findIndex((layer) => layer.id === id);

interface Flow {
  name: string;
  steps: Array<[layer: string, text: string]>;
}
const flows: Flow[] = [
  {
    name: 'A thread sleeps',
    steps: [
      ['program', 'The thread calls cx.sleep.'],
      ['auris', 'It is the type of the kernel, passed on as it is.'],
      ['kernel', 'The kernel takes the thread off its list, and looks for the next one.'],
      ['port', 'It asks the port for an alarm at the right time, and for a switch.'],
      ['chip', 'The driver writes the time to the timer.'],
      ['esp32', 'The core runs another thread, or waits. Then the timer interrupts it.'],
      ['port', 'The port calls the kernel from the interrupt.'],
      ['kernel', 'The time has come, so the thread is ready again.'],
      ['program', 'It goes on after cx.sleep.'],
    ],
  },
  {
    name: 'A line is printed',
    steps: [
      ['program', 'The thread calls println!.'],
      ['auris', 'The macro formats the line, without a buffer of its own.'],
      ['port', 'The start package hands it to the console.'],
      ['chip', 'The driver writes byte after byte, and waits while the buffer is full.'],
      ['esp32', 'The serial port sends it at 115200 baud.'],
    ],
  },
  {
    name: 'The device starts',
    steps: [
      ['esp32', 'The ROM loads the bootloader.'],
      ['boot', 'It checks the program, and starts one of the two slots.'],
      ['port', 'Stack, vectors, clock. The last crash record goes to flash.'],
      ['kernel', 'All threads are ready. The most urgent one is first.'],
      ['program', 'Your first line of code runs.'],
    ],
  },
  {
    name: 'A new version proves itself',
    steps: [
      ['boot', 'The bootloader notes that the one trial is used, and starts the new version.'],
      ['port', 'The start package sets the watchdog, and waits for five seconds.'],
      ['program', 'Your threads run. If they panic now, the old version comes back.'],
      ['port', 'Five seconds are over. The start package confirms the version.'],
      ['chip', 'The flash driver clears one word in the slot choice.'],
      ['esp32', 'From now on, this is the version to go back to.'],
    ],
  },
];

/* The drawing: slabs of 10 by 10 in an isometric view, one above the other. */
const SIDE = 17;
const FLAT = 0.4;
const THICK = 15;
const GAP = 62;
const WIDTH = 2 * 10 * SIDE * 0.87 + 20;
const TOP = 26;
const HEIGHT = TOP + 20 * SIDE * 0.87 * FLAT * 1.15 + GAP * (layers.length - 1) + THICK + 12;
const spot = (x: number, y: number, level: number): [number, number] => [
  WIDTH / 2 + (x - y) * SIDE * 0.87,
  TOP + (x + y) * SIDE * 0.5 * FLAT * 2 * 0.87 * 1.15 + level * GAP,
];
const shape = (points: Array<[number, number]>) => points.map((point) => point.join(',')).join(' ');
const down = ([x, y]: [number, number]): [number, number] => [x, y + THICK];

function Slab({ layer, level, on }: { layer: Layer; level: number; on: boolean }) {
  const corner = (x: number, y: number) => spot(x, y, level);
  const [left, front, right] = [corner(0, 10), corner(10, 10), corner(10, 0)];
  const planned = layer.parts.every(([, state]) => state === 'planned' || state === 'started');
  // The parts lie in a row along each front edge, so that they show below the next slab.
  const tiles = layer.parts.map(([name, state], i) => {
    const count = layer.parts.length;
    const along = i < Math.ceil(count / 2);
    const place = along ? i : i - Math.ceil(count / 2);
    const each = 9 / (along ? Math.ceil(count / 2) : Math.floor(count / 2)) ;
    const from = 0.5 + place * (along ? each : each * 0.78);
    const to = from + (along ? each : each * 0.78) - 0.4;
    const points: Array<[number, number]> = along
      ? [corner(from, 7.9), corner(to, 7.9), corner(to, 9.4), corner(from, 9.4)]
      : [corner(7.9, from), corner(9.4, from), corner(9.4, to), corner(7.9, to)];
    return <polygon key={name} points={shape(points)} className="tile" data-state={state} />;
  });
  return (
    <g className="au-slab" data-on={on || undefined} data-planned={planned || undefined}>
      <polygon points={shape([left, front, down(front), down(left)])} className="side" />
      <polygon points={shape([front, right, down(right), down(front)])} className="side dark" />
      <polygon points={shape([corner(0, 0), right, front, left])} className="top" />
      {tiles}
    </g>
  );
}

export default function SystemLayers() {
  const [chosen, setChosen] = useState('kernel');
  const [flow, setFlow] = useState<Flow>();
  const [step, setStep] = useState(0);
  const active = flow ? flow.steps[step][0] : chosen;
  const level = at(active);
  const layer = layers[level];

  useEffect(() => {
    if (!flow || step >= flow.steps.length - 1) return;
    const timer = setTimeout(() => setStep(step + 1), 2600);
    return () => clearTimeout(timer);
  }, [flow, step]);

  const before = flow && step > 0 ? at(flow.steps[step - 1][0]) : undefined;
  const [x] = spot(10, 10, 0);
  const edge = (i: number) => spot(10, 10, i)[1];
  const choose = (id: string) => {
    setFlow(undefined);
    setChosen(id);
  };
  return (
    <div className="au-layers">
      <div className="au-flows" role="group" aria-label="Follow a call through the layers">
        <span>Follow</span>
        {flows.map((entry) => (
          <button
            key={entry.name}
            type="button"
            aria-pressed={entry === flow}
            onClick={() => {
              setFlow(entry);
              setStep(0);
            }}
          >
            {entry.name}
          </button>
        ))}
      </div>
      <div className="au-layers-main">
        <div className="au-stack">
          <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} aria-hidden="true">
            {layers
              .map((entry, i) => ({ entry, i }))
              .reverse()
              .map(({ entry, i }) => (
                <g key={entry.id}>
                  {/* The bridges to the layer below: thin posts at the front, and none to what is not there yet. */}
                  {i < layers.length - 1 &&
                    [-34, -26, -18, 18, 26, 34].map((shift) => (
                      <line
                        key={shift}
                        x1={x + shift}
                        x2={x + shift}
                        y1={edge(i) + THICK - Math.abs(shift) * 0.46}
                        y2={edge(i + 1) - Math.abs(shift) * 0.46}
                        className="bridge"
                        data-on={(!flow && i === level) || undefined}
                        data-planned={entry.id === 'services' || undefined}
                      />
                    ))}
                  {/* biome-ignore lint/a11y: the buttons beside the drawing do the same. */}
                  <g onClick={() => choose(entry.id)} className="cursor-pointer">
                    <Slab layer={entry} level={i} on={i === level} />
                  </g>
                </g>
              ))}
            {before !== undefined && before !== level && (
              <path
                key={`${flow?.name}${step}`}
                d={`M${x} ${edge(before) + (before < level ? THICK : 0)}V${edge(level) + (before < level ? 0 : THICK)}`}
                className="signal"
                pathLength="1"
              />
            )}
          </svg>
          <ol>
            {layers.map((entry, i) => (
              <li key={entry.id} style={{ top: `${((spot(10, 0, i)[1] + THICK / 2) / HEIGHT) * 100}%` }}>
                <button type="button" aria-pressed={i === level} onClick={() => choose(entry.id)}>
                  {entry.name}
                </button>
              </li>
            ))}
          </ol>
        </div>
        <div className="au-layer-text" role="status">
          <p className="au-layer-name">{layer.name}</p>
          {flow ? (
            <>
              <p className="au-layer-step">{flow.steps[step][1]}</p>
              <ol className="au-flow-steps">
                {flow.steps.map(([id, text], i) => (
                  <li key={`${id}${text}`}>
                    <button
                      type="button"
                      aria-current={i === step ? 'step' : undefined}
                      data-done={i < step || undefined}
                      onClick={() => setStep(i)}
                    >
                      {layers[at(id)].name}
                    </button>
                  </li>
                ))}
              </ol>
            </>
          ) : (
            <>
              <p>{layer.text}</p>
              <ul className="au-layer-parts">
                {layer.parts.map(([name, state]) => (
                  <li key={name}>
                    <span>{name}</span>
                    <span data-state={state}>{stateNames[state]}</span>
                  </li>
                ))}
              </ul>
              {layer.bridge && (
                <div className="au-layer-bridge">
                  <p>Bridge to the layer below</p>
                  <p>{layer.bridge}</p>
                </div>
              )}
              {layer.url && <Link to={layer.url}>Read more</Link>}
            </>
          )}
        </div>
      </div>
    </div>
  );
}
