import { ArrowLeft, ArrowRight, X } from 'lucide-react';
import { useState } from 'react';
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
  /** The layer at the other end of the bridge, if it is not the next one. */
  to?: string;
  /** Lies beside the way down to the kernel, and has a bridge of its own. */
  beside?: boolean;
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
    to: 'kernel',
  },
  {
    id: 'drivers',
    name: 'Device drivers',
    text: 'The parts that you connect, such as a button, a light or a sensor. A driver names no chip and no pin. The board file says how the part is wired.',
    url: '/docs/boards/board-files',
    parts: [
      ['Button', 'started'],
      ['Light', 'started'],
      ['Indicator', 'started'],
      ['Distance sensor', 'started'],
      ['Voltage', 'started'],
    ],
    bridge: 'For pins and buses, the common Rust traits of embedded-hal. This bridge goes past the kernel, to the drivers of the chip.',
    to: 'chip',
    beside: true,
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
    name: 'Board port',
    text: 'Fills in that list for one chip: how it starts, how it switches threads, and what survives a crash. The first port works, and each new chip gets one of its own.',
    url: '/docs/boards/espressif/esp32-devkit-v1/start-up',
    parts: [['Start-up', 'works'], ['Switch', 'works'], ['Interrupts', 'works'], ['Crash records', 'works']],
    bridge: 'Rust functions over the registers of the chip, such as set the alarm or send a byte.',
  },
  {
    id: 'chip',
    name: 'Chip drivers',
    text: 'The registers of your chip. The radio driver is the only place where code from its maker is allowed.',
    url: '/docs/boards/espressif/esp32-devkit-v1/clock-and-timers',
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
    id: 'board',
    name: 'Your board',
    text: 'The hardware that you choose. What works here is shown on the first board, and more are to come.',
    url: '/docs/boards',
    parts: [['Core 0', 'works'], ['Core 1', 'planned'], ['ROM', 'works'], ['Flash', 'works'], ['More boards', 'planned']],
  },
];
const stateNames: Record<State, string> = {
  works: 'Works',
  branch: 'On a phase branch',
  started: 'In development',
  planned: 'Planned',
};
const at = (id: string) => layers.findIndex((layer) => layer.id === id);
/** The level at the other end of a layer's bridge. */
const below = (level: number) => (layers[level].to ? at(layers[level].to) : level + 1);

interface Flow {
  /** Goes on after "What happens when". */
  name: string;
  steps: Array<[layer: string, text: string]>;
}
const flows: Flow[] = [
  {
    name: 'a thread sleeps',
    steps: [
      ['program', 'The thread calls cx.sleep.'],
      ['auris', 'It is the type of the kernel, passed on as it is.'],
      ['kernel', 'The kernel takes the thread off its list, and looks for the next one.'],
      ['port', 'It asks the port for an alarm at the right time, and for a switch.'],
      ['chip', 'The driver writes the time to the timer.'],
      ['board', 'The core runs another thread, or waits. Then the timer interrupts it.'],
      ['port', 'The port calls the kernel from the interrupt.'],
      ['kernel', 'The time has come, so the thread is ready again.'],
      ['program', 'It goes on after cx.sleep.'],
    ],
  },
  {
    name: 'a line is printed',
    steps: [
      ['program', 'The thread calls println!.'],
      ['auris', 'The macro formats the line, without a buffer of its own.'],
      ['port', 'The start package hands it to the console.'],
      ['chip', 'The driver writes byte after byte, and waits while the buffer is full.'],
      ['board', 'The serial port sends it at 115200 baud.'],
    ],
  },
  {
    name: 'the device starts',
    steps: [
      ['board', 'The ROM loads the bootloader.'],
      ['boot', 'It checks the program, and starts one of the two slots.'],
      ['port', 'Stack, vectors, clock. The last crash record goes to flash.'],
      ['kernel', 'All threads are ready. The most urgent one is first.'],
      ['program', 'Your first line of code runs.'],
    ],
  },
  {
    name: 'a new version is tried',
    steps: [
      ['boot', 'The bootloader notes that the one trial is used, and starts the new version.'],
      ['port', 'The start package sets the watchdog, and waits for five seconds.'],
      ['program', 'Your threads run. If they panic now, the old version comes back.'],
      ['port', 'Five seconds are over. The start package confirms the version.'],
      ['chip', 'The flash driver clears one word in the slot choice.'],
      ['board', 'From now on, this is the version to go back to.'],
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

const isPlanned = (layer: Layer) =>
  layer.parts.every(([, state]) => state === 'planned' || state === 'started');

/** The posts of a bridge: where each one stands, and its two ends. */
function posts(layer: Layer, level: number): Array<[x: number, from: number, to: number]> {
  const end = below(level);
  if (layer.beside)
    return [1.6, 2.1, 2.6, 4, 4.5, 5].map((y) => {
      const [x, from] = spot(10, y, level);
      return [x, from + THICK, spot(10, y, end)[1]];
    });
  const [x, from] = spot(10, 10, level);
  return [-34, -26, -18, 18, 26, 34].map((shift) => {
    const rise = Math.abs(shift) * 0.46;
    return [x + shift, from + THICK - rise, spot(10, 10, end)[1] - rise];
  });
}

function Slab({ layer, level, on }: { layer: Layer; level: number; on: boolean }) {
  const corner = (x: number, y: number) => spot(x, y, level);
  // A layer beside the kernel leaves the front corner free for the bridge that passes it.
  const [back, end] = layer.beside ? [5.4, 7] : [0, 10];
  const [left, front, right] = [corner(back, end), corner(10, end), corner(10, 0)];
  const planned = isPlanned(layer);
  // The parts lie in a row along each front edge, so that they show below the next slab.
  const tiles = layer.parts.map(([name, state], i) => {
    const count = layer.parts.length;
    if (layer.beside) {
      const each = 6.2 / count;
      const [from, to] = [0.5 + i * each, 0.5 + (i + 1) * each - 0.3];
      const points = [corner(7.6, from), corner(9.4, from), corner(9.4, to), corner(7.6, to)];
      return <polygon key={name} points={shape(points)} className="tile" data-state={state} />;
    }
    const along = i < Math.ceil(count / 2);
    const place = along ? i : i - Math.ceil(count / 2);
    const each = 9 / (along ? Math.ceil(count / 2) : Math.floor(count / 2));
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
      <polygon points={shape([corner(back, 0), right, front, left])} className="top" />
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

  const before = flow && step > 0 ? at(flow.steps[step - 1][0]) : undefined;
  const [x] = spot(10, 10, 0);
  /** Whether a layer has no part in the story that is shown. */
  const aside = (id: string) => (flow && !flow.steps.some(([at]) => at === id)) || undefined;
  const edge = (i: number) => spot(10, 10, i)[1];
  const choose = (id: string) => {
    setFlow(undefined);
    setChosen(id);
  };
  return (
    <div className="au-layers">
      <div className="au-layers-main">
        <div className="au-stack">
          <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} aria-hidden="true">
            {layers
              .map((entry, i) => ({ entry, i }))
              .reverse()
              .map(({ entry, i }) => (
                <g key={entry.id} className="au-level" data-aside={aside(entry.id)}>
                  {/* The bridges to the layer below: thin posts at the front, and none to what is not there yet. */}
                  {i < layers.length - 1 &&
                    posts(entry, i).map(([post, from, to]) => (
                      <line
                        key={post}
                        x1={post}
                        x2={post}
                        y1={from}
                        y2={to}
                        className="bridge"
                        data-on={(!flow && i === level) || undefined}
                        data-planned={isPlanned(entry) || undefined}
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
              <li key={entry.id} data-aside={aside(entry.id)} style={{ top: `${((spot(10, 0, i)[1] + THICK / 2) / HEIGHT) * 100}%` }}>
                <button type="button" aria-pressed={i === level} onClick={() => choose(entry.id)}>
                  {entry.name}
                </button>
              </li>
            ))}
          </ol>
        </div>
        {flow ? (
          <div className="au-story">
            <div className="au-story-head">
              <h3>When {flow.name}</h3>
              <button type="button" onClick={() => choose(active)} aria-label="Back to the layers">
                <X />
              </button>
            </div>
            <ol>
              {flow.steps.map(([id, text], i) => (
                <li key={text}>
                  <button
                    type="button"
                    aria-current={i === step ? 'step' : undefined}
                    data-done={i < step || undefined}
                    onClick={() => setStep(i)}
                  >
                    <strong>{layers[at(id)].name}</strong>
                    <span>{text}</span>
                  </button>
                </li>
              ))}
            </ol>
            <div className="au-story-act">
              <button
                type="button"
                className="au-button"
                aria-label="The step before"
                disabled={step === 0}
                onClick={() => setStep(step - 1)}
              >
                <ArrowLeft />
              </button>
              <button
                type="button"
                className="au-button"
                data-primary
                onClick={() => setStep((step + 1) % flow.steps.length)}
              >
                {step + 1 < flow.steps.length ? 'Next step' : 'From the start'}
                {step + 1 < flow.steps.length && <ArrowRight />}
              </button>
              <p role="status">
                Step {step + 1} of {flow.steps.length}
                <span className="sr-only">
                  : {layer.name}. {flow.steps[step][1]}
                </span>
              </p>
            </div>
          </div>
        ) : (
          <div className="au-layer-text">
            <div role="status">
              <p className="au-layer-name">{layer.name}</p>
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
                  <p>Bridge to: {layers[below(level)].name}</p>
                  <p>{layer.bridge}</p>
                </div>
              )}
              {layer.url && <Link to={layer.url}>Read more</Link>}
            </div>
            <div className="au-stories">
              <h3>What happens when…</h3>
              <ul>
                {flows.map((entry) => (
                  <li key={entry.name}>
                    <button
                      type="button"
                      onClick={() => {
                        setFlow(entry);
                        setStep(0);
                      }}
                    >
                      {entry.name}
                      <ArrowRight />
                    </button>
                  </li>
                ))}
              </ul>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
