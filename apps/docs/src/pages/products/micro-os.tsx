import { Minus, Pause, Play, Plus } from 'lucide-react';
import { type CSSProperties, useEffect, useRef, useState } from 'react';
import { Link } from 'react-router';
import { Boards } from '@/components/boards';
import { Snippet } from '@/components/code';
import { Points, ProductPage, Section, Today } from '@/components/product';
import { profiles } from '@/components/profiles';
import { statusText } from '@/data/status';
import { compared, variants } from '@/data/variants';
import { after, begin, columns, press, running, step, threads } from '@/lib/scheduler';

/** Three threads on one core, moving on. The reader makes the urgent one wake. */
function Scheduler() {
  const [now, setNow] = useState(begin);
  const [moving, setMoving] = useState(
    () => !matchMedia('(prefers-reduced-motion: reduce)').matches,
  );
  const [seen, setSeen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!box.current) return;
    const observer = new IntersectionObserver(([entry]) => setSeen(entry.isIntersecting));
    observer.observe(box.current);
    return () => observer.disconnect();
  }, []);
  useEffect(() => {
    if (!moving || !seen) return;
    const timer = setInterval(() => setNow(step), 90);
    return () => clearInterval(timer);
  }, [moving, seen]);

  const runs = running(now);
  const first = now.time - now.past.length;
  const width = 480 / columns;
  return (
    <div ref={box} className="au-dark au-scheduler">
      <p className="au-dark-title">
        <span>One core, three threads</span>
        <button
          type="button"
          onClick={() => setMoving(!moving)}
          aria-label={moving ? 'Pause the drawing' : 'Let the drawing run'}
        >
          {moving ? <Pause /> : <Play />}
        </button>
      </p>
      <svg viewBox="0 0 480 204" role="img" aria-label="Who ran over time. Only one thread runs at any moment, the most urgent one that has something to do.">
        {threads.map(({ name, priority }, row) => (
          <g key={name} transform={`translate(0 ${row * 68})`} data-thread={name} data-now={runs === name || undefined}>
            <text x="0" y="14">
              {name}
            </text>
            <text x="480" y="14" textAnchor="end" className="faint">
              priority {priority}
            </text>
            <rect y="24" width="480" height="28" rx="6" className="rail" />
            {now.past.map((ran, i) => {
              // One bar for each stretch, so there are no seams in it.
              if (ran !== name || now.past[i - 1] === name) return null;
              const end = now.past.findIndex((other, k) => k > i && other !== name);
              const length = (end < 0 ? now.past.length : end) - i;
              return <rect key={first + i} x={i * width} y="24" width={length * width} height="28" />;
            })}
          </g>
        ))}
        {now.pressed.map((time) => (
          <path key={time} d={`M${(time - first) * width} 20v36m0 32v36m0 32v36`} className="press" />
        ))}
      </svg>
      <div className="au-scheduler-act">
        <button
          type="button"
          className="au-button"
          data-primary
          onClick={() => setNow((old) => (moving ? press(old) : after(press(old), 14)))}
        >
          Press the stop button
        </button>
        <p>
          <strong>{runs} runs.</strong>{' '}
          {
            {
              pump: 'It is the most urgent, so everything else waits.',
              sensor: 'It has a new value, and log waits.',
              log: 'Nothing more urgent has anything to do.',
            }[runs]
          }
        </p>
      </div>
      <p className="faint">Simplified, and much slower than the real kernel.</p>
    </div>
  );
}

/* Places on a ruler from 32 KiB to 64 MiB, on which each doubling is as wide as the last. */
const spans: Record<string, [from: number, to: number]> = {
  nano: [0, 3],
  lite: [4, 5],
  micro: [6, 6],
  'micro-plus': [7, 9],
  edge: [10, 11],
};
const ends = ['32 KiB', '256 KiB', '2 MiB', '16 MiB'];

const colour = (profile: (typeof profiles)[number]) =>
  ({ '--au-mark': profile.mark, '--au-mark-text': `var(--auris-${profile.id}-text)` }) as CSSProperties;

/** The five variants on one ruler of flash, and what the chosen one holds. */
function Family() {
  const [id, setId] = useState('micro');
  const chosen = profiles.find((profile) => profile.id === id) ?? profiles[2];
  const variant = variants[chosen.id];
  return (
    <div className="au-variants">
      <div className="au-ruler">
        {profiles.map((profile) => {
          const [from, to] = spans[profile.id];
          return (
            <button
              key={profile.id}
              type="button"
              aria-pressed={profile === chosen}
              onClick={() => setId(profile.id)}
              style={{ ...colour(profile), gridColumn: `${from + 1} / ${to + 2}` }}
            >
              <span>{profile.name.replace('Auris ', '')}</span>
            </button>
          );
        })}
        {ends.map((end, i) => (
          <span key={end} className="au-ruler-mark" style={{ gridColumn: `${i * 3 + 1} / span 3` }}>
            {end}
          </span>
        ))}
      </div>
      <div className="au-variant" style={colour(chosen)} role="status">
        <div className="au-variant-head">
          <div>
            <img src={chosen.light} alt={chosen.name} className="dark:hidden" />
            <img src={chosen.dark} alt={chosen.name} className="not-dark:hidden" />
          </div>
          <div>
            <p className="au-variant-purpose">{variant.lead}</p>
            <p className="faint">{variant.devices}</p>
          </div>
          <div>
            <p className="au-variant-flash">{chosen.flash}</p>
            <p className="faint">budget for the whole flash</p>
            <p className="au-chip" data-state={chosen.state}>
              {statusText[chosen.state]}
            </p>
          </div>
        </div>
        <div className="au-variant-lists">
          <div>
            <h3>{chosen.state === 'Planned' ? 'Meant to come with it' : 'Comes with it'}</h3>
            <ul>
              {variant.comes.map((item) => (
                <li key={item}>
                  <Plus aria-hidden="true" />
                  {item}
                </li>
              ))}
            </ul>
          </div>
          <div>
            <h3>Left out, or still open</h3>
            <ul>
              {variant.leaves.map((item) => (
                <li key={item}>
                  <Minus aria-hidden="true" />
                  {item}
                </li>
              ))}
            </ul>
          </div>
        </div>
        <div className="au-fit">
          <h3>
            {chosen.state === 'Planned' ? "Today's parts in its flash" : 'Its flash'}, {variant.flashName}
          </h3>
          <div aria-hidden="true">
            {variant.parts.map(([name, size, kind]) => (
              <span key={name} data-kind={kind} style={{ flexGrow: size }} title={`${name}, ${size} KiB`}>
                {size / variant.flash > 0.2 && name}
              </span>
            ))}
          </div>
          <ul>
            {variant.parts.map(([name, size, kind]) => (
              <li key={name} data-kind={kind}>
                {name} <span>{size >= 10240 ? `${Math.round(size / 1024)} MiB` : `${size} KiB`}</span>
              </li>
            ))}
          </ul>
          <p className="faint">{variant.fit}</p>
        </div>
      </div>
    </div>
  );
}

/** All five side by side. */
function Compared() {
  return (
    <div className="au-compared" tabIndex={0} role="region" aria-label="The variants side by side">
      <table>
        <thead>
          <tr>
            <td />
            {profiles.map((profile) => (
              <th key={profile.id} scope="col" style={colour(profile)}>
                {profile.name.replace('Auris ', '')}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {compared.map(([what, ...marks]) => (
            <tr key={what}>
              <th scope="row">{what}</th>
              {marks.map((mark, i) => (
                <td key={profiles[i].id} data-mark={mark}>
                  {mark === 'Example' ? 'In an example' : mark}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export default function MicroOs() {
  return (
    <ProductPage
      name="Auris Micro OS"
      headline="A small system that keeps time."
      lead="The pump has to stop now, also while the device writes a log. Auris Micro OS always runs the most urgent thread. It is written in Rust, for microcontrollers with little memory."
      start={['Get started', '/docs/quick-start']}
      hero={<Scheduler />}
      closing={{
        title: 'Start with one thread.',
        text: 'Install the command, create a project, and run it on your board.',
      }}
    >
      <Section
        id="family"
        title="One system, five sizes"
        text="Every variant is the same system, with a budget that fits the device. Your program keeps its threads and its habits when the product grows. Choose one to see what it holds."
      >
        <Family />
      </Section>

      <Section
        title="Side by side"
        text="Nano, Lite and Micro work today, on the first board. Tested means that it passed there, but your program cannot use it yet. Planned is a direction, and open means that it is not decided."
      >
        <Compared />
      </Section>

      <Section
        title="The work below your product"
        text={
          <>
            Every device needs these, and none of them is what you sell. So they are done once, here, and
            tested hard. <Link to="/micro-os/kernel">Meet the kernel below it all</Link>
          </>
        }
      >
        <Points
          points={[
            {
              title: 'In time',
              text: 'Fixed priorities, and no periodic tick. A more urgent thread takes over at once.',
              url: '/docs/kernel/threads',
            },
            {
              title: 'Mistakes that do not compile',
              text: 'A call that could block an interrupt is refused by the compiler, not found in the field.',
              url: '/docs/kernel/interrupts',
            },
            {
              title: 'It says what went wrong',
              text: 'A crash record survives the reset. It names the thread, the line and the reason.',
              url: '/docs/kernel/crash-records',
            },
            {
              title: 'Threads that work together',
              text: 'Semaphores, mutexes with priority inheritance, queues, event flags and notifications.',
              url: '/docs/kernel/primitives',
            },
            {
              title: 'Its own code, down to the chip',
              text: 'The kernel, the start-up and the bootloader link no package from the maker of the chip.',
              url: '/docs/boards/espressif/esp32-devkit-v1/start-up',
            },
            {
              title: 'Ready for the next chip',
              text: 'The kernel reaches the chip through one small interface. It already builds for RISC-V.',
              url: '/docs/kernel/ports',
            },
          ]}
        />
      </Section>

      <Boards />

      <Section
        title="Your program is just its threads"
        text={
          <>
            One package, one line to start, and a stack whose size you choose.{' '}
            <Link to="/docs/sdk/hello">Read about hello, with a picture for each name</Link>
          </>
        }
      >
        <div className="au-code">
          <Snippet name="program" title="src/main.rs" />
          <ol>
            <li>
              <strong>A <Link to="/docs/kernel/reference/threads#stack">stack</Link> of its own.</strong> 4,096 bytes, set aside when the program is built. The
              kernel never allocates memory.
            </li>
            <li>
              <strong>A <Link to="/docs/kernel/reference/threads#priority">priority</Link>.</strong> It decides who runs. Threads with the same one take turns.
            </li>
            <li>
              <strong>Sleep until, not sleep for.</strong> The next second starts on time, however long
              the line took to print. That is what a{' '}
              <Link to="/docs/kernel/reference/time#duration">duration</Link> is for.
            </li>
            <li>
              <strong>A pass to wait.</strong> <code>cx</code>, the{' '}
              <Link to="/docs/kernel/reference/context#threadcx">thread context</Link>, proves that this
              code may sleep. An interrupt handler has none.
            </li>
          </ol>
        </div>
      </Section>

      <Section
        title="Measured on the board"
        text={
          <>
            On the first board, with one core at 240 MHz. The times hold for 99 of 100 samples.{' '}
            <Link to="/docs/kernel/performance">See all results</Link>
          </>
        }
      >
        <dl className="au-panels" data-count="3">
          {[
            ['4.0 µs', 'from one thread to the next'],
            ['5.2 µs', 'from an interrupt to the waiting thread, on an idle system'],
            ['3.3 KiB', 'of memory for the kernel, without stacks'],
          ].map(([value, text]) => (
            <div key={value}>
              <dt>{value}</dt>
              <dd>{text}</dd>
            </div>
          ))}
        </dl>
      </Section>

      <Today
        works={[
          'The first port, for one core of the ESP32, revision 3.0 or newer',
          'Threads, time, primitives, interrupts and crash records',
          'Board files, and a program that names devices instead of pins',
          'A bootloader with two slots and a way back',
          'The Nano, Lite and Micro variants. Nano and Lite ran on a board with more flash than they use',
          'A supervisor that restarts the device when a thread hangs, and names it',
          'Light and deep sleep, schedules and the time of day. The current is not measured yet',
          'A shell on the running device, in a release only for the owner of a key',
          'UART, SPI, PWM, pulse capture and 1-Wire, tried with nothing connected',
        ]}
        tested={['Settings that last. The store works on the board, but the auris package does not offer it yet']}
        planned={[
          'A normal release. So far, there are only previews',
          'The 24-hour stress run. The longest so far took 30 minutes and found no fault',
          'Drivers with real parts. Buttons, lights, a distance and a voltage are tested with simulated ones',
          'The second core, ports for other chips, Micro Plus and Edge',
        ]}
      />
    </ProductPage>
  );
}
