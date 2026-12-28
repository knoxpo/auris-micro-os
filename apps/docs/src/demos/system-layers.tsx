import { ArrowLeft, ArrowRight, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { Link } from 'react-router';
import { GAP, offsets, progress, stretch } from '../chip';
import { bundle } from '../lanes';
import { phase4 } from '../status';

type State = 'works' | 'tested' | 'simulated' | 'started' | 'planned';
/** What phase 4 brings. */
const next: State = phase4 === 'Works' ? 'works' : 'tested';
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
    parts: [['Threads', 'works'], ['auris::main', 'started'], ['Board file', 'works']],
    bridge: 'One dependency. A program names auris, and nothing below it.',
  },
  {
    id: 'services',
    name: 'Services',
    text: 'Optional parts that a program will be able to ask for. What it does not ask for stays out of the image.',
    url: '/docs/status',
    parts: [['Updates by cable', next], ['Settings', next], ['Supervisor', next], ['Connect', 'started'], ['Power', 'planned']],
    bridge: 'Comes next. Today, programs go straight to the auris package.',
  },
  {
    id: 'auris',
    name: 'The auris package',
    text: 'Everything that a program may use, in one place. A new chip changes nothing here.',
    url: '/docs/sdk/package',
    parts: [['Decorators', 'started'], ['println!', 'works'], ['Board module', 'works']],
    bridge: 'The same types. auris passes on the threads and primitives of the kernel.',
    to: 'kernel',
  },
  {
    id: 'drivers',
    name: 'Device drivers',
    text: 'The parts that you connect, such as a button, a light or a sensor. A driver names no chip and no pin. The board file says how the part is wired.',
    url: '/docs/sdk/devices',
    parts: [
      ['Button', 'simulated'],
      ['Light', 'simulated'],
      ['Indicator', 'simulated'],
      ['Distance sensor', 'simulated'],
      ['Voltage', 'simulated'],
    ],
    bridge: 'For pins and buses, the common Rust traits of embedded-hal. This bridge goes past the kernel, to the drivers of the chip.',
    to: 'chip',
    beside: true,
  },
  {
    id: 'kernel',
    name: 'Kernel',
    text: 'Decides which thread runs, and wakes those that wait. It knows no chip and allocates no memory.',
    url: '/docs/kernel',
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
    text: 'The registers of your chip. The radio driver is the only place where code from its maker is allowed. An example uses it to connect to a phone.',
    url: '/docs/boards/espressif/esp32-devkit-v1/clock-and-timers',
    parts: [['Clock', 'works'], ['Serial', 'works'], ['Pins', 'works'], ['Flash', 'works'], ['Radio', 'works']],
    bridge: 'A shared layout of the flash, so that the program can confirm itself to the bootloader.',
  },
  {
    id: 'boot',
    name: 'Bootloader',
    text: 'Runs first, checks every byte of the program, and goes back if a new version fails.',
    url: '/docs/ota/slots',
    parts: [['Two slots', 'works'], ['Trial', 'works'], ['Rescue by cable', next], ['Signed start', 'planned']],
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
  tested: 'Tested, comes next',
  simulated: 'Tested without real parts',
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
  layer.parts.every(([, state]) => state !== 'works' && state !== 'simulated');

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

/** The cover of the closed chip, made like the processor at the top of the page. */
function Lid() {
  const high = 9;
  const corner = (x: number, y: number): [number, number] => [spot(x, y, 0)[0], spot(x, y, 0)[1] - high];
  const low = ([x, y]: [number, number]): [number, number] => [x, y + high];
  const square = (from: number, to: number) =>
    shape([corner(from, from), corner(to, from), corner(to, to), corner(from, to)]);
  const [left, front, right] = [corner(0, 10), corner(10, 10), corner(10, 0)];
  const wires = [3.9, 4.45, 5, 5.55, 6.1].flatMap((at) =>
    [[corner(at, 6.7), corner(5 + (at - 5) * 2, 8.4)], [corner(6.7, at), corner(8.4, 5 + (at - 5) * 2)],
     [corner(at, 3.3), corner(5 + (at - 5) * 2, 1.6)], [corner(3.3, at), corner(1.6, 5 + (at - 5) * 2)]],
  );
  return (
    <g className="au-lid">
      <polygon points={shape([left, front, low(front), low(left)])} className="edge" />
      <polygon points={shape([front, right, low(right), low(front)])} className="edge dark" />
      <polygon points={square(0, 10)} className="cover" />
      <polygon points={square(1.2, 8.8)} className="frame" />
      {wires.map(([from, to]) => (
        <path key={`${from}${to}`} d={`M${from}L${to}`} className="wire" />
      ))}
      <polygon points={square(3.3, 6.7)} className="die" />
    </g>
  );
}

/** The gold contacts along the two front edges of the lowest layer. */
function Contacts() {
  const level = layers.length - 1;
  return Array.from({ length: 11 }, (_, i) => 0.6 + i * 0.76).flatMap((from) =>
    [false, true].map((right) => {
      const corner = (along: number, out: number) =>
        down(right ? spot(10 + out, along, level) : spot(along, 10 + out, level));
      const points = [corner(from, -0.1), corner(from + 0.4, -0.1), corner(from + 0.4, 0.75), corner(from, 0.75)];
      return <polygon key={`${from}${right}`} points={shape(points)} className="contact" />;
    }),
  );
}

/** How long the chip takes to come apart and to close, in milliseconds. */
const OPENS = 1900;
const CLOSES = 1000;

/**
 * Takes the chip apart when its top has come up to the middle of the window, and closes it when it
 * goes back down. Without motion it is always open.
 */
function useChip(chip: boolean) {
  const root = useRef<HTMLDivElement>(null);
  const force = useRef<() => void>(undefined);
  useEffect(() => {
    const element = root.current;
    if (!element || !chip) return;
    const slabs = [...element.querySelectorAll<SVGGElement>('[data-slab]')];
    const bridges = [...element.querySelectorAll<SVGLineElement>('.bridge')].map((line) => ({
      line,
      ends: [Number(line.dataset.level), Number(line.dataset.to)],
      from: line.y1.baseVal.value,
      to: line.y2.baseVal.value,
    }));
    const guides = [...element.querySelectorAll<SVGLineElement>('.guide')];
    const names = [...element.querySelectorAll<HTMLElement>('[data-name]')];
    const lid = element.querySelector<SVGGElement>('.au-lid');
    const last = layers.length - 1;
    const still = matchMedia('(prefers-reduced-motion: reduce)');
    let open = still.matches ? 1 : 0;
    let goal = open;
    let held = false;
    let frame = 0;
    let before = 0;

    const show = () => {
      const moved = offsets(open, layers.length);
      const shares = progress(open, layers.length);
      for (const slab of slabs) slab.setAttribute('transform', `translate(0 ${moved[Number(slab.dataset.slab)]})`);
      for (const { line, ends, from, to } of bridges)
        line.setAttribute('transform', stretch(from, to, moved[ends[0]], moved[ends[1]]));
      for (const guide of guides) guide.setAttribute('y1', String(Number(guide.dataset.from) + moved[last]));
      for (const name of names)
        name.style.opacity = String(Math.min(1, Math.max(0, shares[Number(name.dataset.name)] * 3 - 2)));
      // The cover goes first.
      const lift = Math.min(1, open / 0.3);
      if (lid) {
        lid.setAttribute('transform', `translate(0 ${-22 * lift * lift})`);
        lid.style.opacity = String(1 - lift);
      }
      element.toggleAttribute('data-open', open === 1);
      element.toggleAttribute('data-moving', open > 0 && open < 1);
    };
    const move = (now: number) => {
      const step = Math.min(now - before, 50);
      before = now;
      open = goal > open ? Math.min(1, open + step / OPENS) : Math.max(0, open - step / CLOSES);
      show();
      frame = open === goal ? 0 : requestAnimationFrame(move);
    };
    const go = () => {
      if (still.matches) {
        open = goal = 1;
        show();
      } else if (open !== goal && !frame) {
        before = performance.now();
        frame = requestAnimationFrame(move);
      }
    };
    const look = () => {
      const place = (element.querySelector('svg') ?? element).getBoundingClientRect().top / innerHeight;
      if (place > 1) held = false;
      if (place < 0.48) goal = 1;
      else if (place > 0.66 && !held) goal = 0;
      go();
    };
    // Whoever uses the layers wants to see them.
    force.current = () => {
      held = true;
      goal = 1;
      go();
    };
    look();
    // A visit that starts further down finds the chip open.
    if (goal && !still.matches && element.getBoundingClientRect().bottom < 0) open = 1;
    show();
    addEventListener('scroll', look, { passive: true });
    addEventListener('resize', look);
    still.addEventListener('change', look);
    return () => {
      cancelAnimationFrame(frame);
      force.current = undefined;
      removeEventListener('scroll', look);
      removeEventListener('resize', look);
      still.removeEventListener('change', look);
    };
  }, [chip]);
  return { root, use: () => force.current?.() };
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

/** The layers. With `chip`, they are a closed chip first, which comes apart when the reader gets there. */
export default function SystemLayers({ chip = false }: { chip?: boolean }) {
  const { root, use } = useChip(chip);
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
    <div ref={root} className="au-layers" data-chip={chip || undefined} onClick={use} onFocus={use}>
      <div className="au-layers-main">
        <div className="au-stack">
          <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} aria-hidden="true">
            {/* While the chip is closed, its lanes go on to the edge of the panel. */}
            {chip &&
              bundle(x, 4, 9).map((lane) => {
                const end = edge(layers.length - 1) + THICK - Math.abs(lane - x) * 0.46;
                return <line key={lane} x1={lane} x2={lane} y1={end} y2={end} data-from={end} className="guide" />;
              })}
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
                        data-level={i}
                        data-to={below(i)}
                        data-on={(!flow && i === level) || undefined}
                        data-planned={isPlanned(entry) || undefined}
                      />
                    ))}
                  {/* biome-ignore lint/a11y: the buttons beside the drawing do the same. */}
                  <g onClick={() => choose(entry.id)} className="cursor-pointer" data-slab={i}>
                    {chip && i === layers.length - 1 && <Contacts />}
                    <Slab layer={entry} level={i} on={i === level} />
                  </g>
                </g>
              ))}
            {chip && <Lid />}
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
              <li key={entry.id} data-name={i} data-aside={aside(entry.id)} style={{ top: `${((spot(10, 0, i)[1] + THICK / 2) / HEIGHT) * 100}%` }}>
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
