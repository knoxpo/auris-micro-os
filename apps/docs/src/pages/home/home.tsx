import { ArrowRight } from 'lucide-react';
import { type ReactNode, useLayoutEffect, useRef, useState } from 'react';
import { Link } from 'react-router';
import { BoardLanes } from './board-lanes';
import { Boards } from '@/components/boards';
import { CliScene } from './cli-scene';
import SystemLayers from '@/demos/system-layers';
import { Hero } from './hero';
import { open } from '@/components/processor/intro';
import type { Outlets } from '@/lib/lanes';
import { besides, systems } from '@/data/compare';
import { ModuleMark } from '@/components/marks';
import { Command, Section, SiteLayout } from '@/components/product';
import { Name } from '@/components/name';
import { ProfilePanel } from '@/components/profiles';
import { type ProductName, products, repository } from '@/data/products';

function Module({
  name,
  url,
  title,
  text,
  note,
  children,
}: {
  name: string;
  url: string;
  title: string;
  text: string;
  note?: string;
  children: ReactNode;
}) {
  return (
    <Link to={url} className="au-module">
      <div className="au-module-text">
        <div className="flex items-center gap-3.5">
          <span className="size-12 flex-none">
            <ModuleMark name={name} />
          </span>
          <h3>{name}</h3>
          {note && <span className="au-chip ms-auto">{note}</span>}
        </div>
        <p className="au-module-title">{title}</p>
        <p>{text}</p>
        <span className="au-more">
          Explore <ArrowRight />
        </span>
      </div>
      <div className="au-module-picture" aria-hidden="true">
        {children}
      </div>
    </Link>
  );
}

/** The layers between a program and the chip. */
function SystemPicture() {
  const layers: Array<[name: string, x: number, y: number, width: number]> = [
    ['Your program', 14, 6, 372],
    ['auris', 14, 50, 372],
    ['Kernel', 14, 94, 180],
    ['Drivers', 206, 94, 180],
    ['Board and chip', 14, 138, 372],
  ];
  return (
    <svg viewBox="0 0 400 178" className="au-diagram">
      {layers.map(([name, x, y, width], i) => (
        <g key={name}>
          <rect x={x} y={y} width={width} height="34" rx="8" className={i ? 'box' : 'box lit'} />
          <text x={x + width / 2} y={y + 22} className="middle">
            {name}
          </text>
        </g>
      ))}
      <path d="M200 40v10M104 84v10M296 84v10M104 128v10M296 128v10" className="wire" />
    </svg>
  );
}

/** Three threads over time. Only one runs at any moment, and the most urgent one goes first. */
function KernelPicture() {
  const rows: Array<[name: string, priority: number, runs: Array<[from: number, to: number]>]> = [
    ['pump', 20, [[60, 84], [186, 214]]],
    ['sensor', 10, [[24, 60], [84, 112], [214, 246]]],
    ['log', 5, [[0, 24], [112, 186], [246, 300]]],
  ];
  return (
    <svg viewBox="0 0 400 176" className="au-lanes">
      {rows.map(([name, priority, runs], row) => (
        <g key={name} transform={`translate(0 ${22 + row * 50})`}>
          <text x="0" y="17">{name}</text>
          <text x="0" y="33" className="faint">priority {priority}</text>
          <path d="M90 13H396" className="rail" />
          {runs.map(([from, to]) => (
            <rect key={from} x={92 + from} y="0" width={to - from - 1.5} height="26" rx="5" data-row={row} />
          ))}
        </g>
      ))}
    </svg>
  );
}

function CliPicture() {
  return (
    <pre className="au-console">
      <b>$ auris flash --monitor</b>
      {`
Built device 0.1.0
  profile     micro
  program     81 of 704 KiB
  bootloader  23 KiB
Wrote device 0.1.0 and restarted the board

`}
      <i>
        {`hello, running for 0 s
hello, running for 1 s
hello, running for 2 s`}
      </i>
      <span className="au-cursor" />
    </pre>
  );
}

function OtaPicture() {
  return (
    <svg viewBox="0 0 400 176" className="au-diagram">
      <rect x="14" y="46" width="140" height="84" rx="10" className="box" />
      <text x="32" y="78">Slot A</text>
      <text x="32" y="100" className="faint">confirmed</text>
      <rect x="246" y="46" width="140" height="84" rx="10" className="box lit" />
      <text x="264" y="78">Slot B</text>
      <text x="264" y="100" className="faint">one trial</text>
      <path d="M154 70h28l12-12h12l12 12h28" className="wire" />
      <path d="M154 70h28l12-12h12l12 12h28" className="wire light" pathLength="100" />
      <path d="M246 106h-28l-12 12h-12l-12-12h-28" className="wire" strokeDasharray="4 5" />
      <text x="200" y="42" className="faint middle">update</text>
      <text x="200" y="142" className="faint middle">or back</text>
    </svg>
  );
}

function ConnectPicture() {
  return (
    <svg viewBox="0 0 400 176" className="au-diagram">
      <rect x="14" y="54" width="116" height="68" rx="10" className="box lit" />
      <text x="72" y="93" className="middle">Device</text>
      <rect x="298" y="26" width="72" height="124" rx="12" className="box" />
      <path d="M326 38h16" className="wire" />
      <text x="334" y="93" className="middle">Phone</text>
      {[0, 1, 2, 3].map((i) => (
        <path key={i} d={`M${158 + i * 28} ${66 - i * 6}a${44 + i * 14} ${44 + i * 14} 0 0 1 0 ${44 + i * 12}`} className="wave" style={{ opacity: 1 - i * 0.2 }} />
      ))}
    </svg>
  );
}

/** What grows around the system: one panel, with a way to each of the three. */
function Ecosystem() {
  const parts: Array<[name: ProductName, text: string, note: string]> = [
    ['Auris Drivers', 'Buttons, lights and sensors. Your program uses them by name.', 'No real parts yet'],
    ['Auris Packages', 'Drivers, libraries and app parts to build on.', 'In development'],
    ['Auris Marketplace', 'One place to find them, and to bring them to your devices.', 'Coming soon'],
  ];
  return (
    <div className="au-ecosystem">
      {parts.map(([name, text, note]) => (
        <Link key={name} to={products.find((product) => product.name === name)?.url ?? '/'}>
          <span className="size-10">
            <ModuleMark name={name} />
          </span>
          <span className="au-chip">{note}</span>
          <h3>{name}</h3>
          <p>{text}</p>
          <span className="au-more">
            Explore <ArrowRight />
          </span>
        </Link>
      ))}
    </div>
  );
}

/** The way to the comparison: Auris on one side, and the systems that a reader may know. */
function Rivals() {
  return (
    <div className="au-rivals">
      <div>
        <h3>Auris, and what you know</h3>
        <p>What Auris does differently, where the other one is ahead, and when to take which.</p>
        <Link to="/compare" className="au-button" data-primary>
          Compare Auris
        </Link>
      </div>
      <ul>
        {systems.map(({ id, name, kind }) => (
          <li key={id}>
            <Link to={besides(id)}>
              <strong>{name}</strong>
              <span>{kind}</span>
              <ArrowRight />
            </Link>
          </li>
        ))}
      </ul>
    </div>
  );
}

const numbers = [
  ['4.0 µs', 'from one thread to the next'],
  ['5.2 µs', 'from an interrupt to the waiting thread, on an idle system'],
  ['3.3 KiB', 'of memory for the kernel, without stacks'],
];

export function Home() {
  const board = useRef<HTMLDivElement>(null);
  const [outlets] = useState<Outlets>(() => ({ rest: null, now: [] }));
  useLayoutEffect(open, []);
  return (
    <SiteLayout title="Auris Micro OS: build closer to hardware">
      <div ref={board} className="au-board">
        <Hero outlets={outlets} />

        <div className="au-wide au-sections">
          <Name />

          <Section
            title="One system and its parts"
            text={
              <>
                Everything between your code and the chip, made to work together.{' '}
                <Link to="/compare">How it compares with other systems</Link>
              </>
            }
          >
            <div className="au-modules">
              <Module
                name="Auris Micro OS"
                url="/micro-os"
                title="Everything below your program"
                text="The kernel, the package for your program, the drivers and the boards. Each layer reaches the next through one small bridge."
              >
                <SystemPicture />
              </Module>
              <Module
                name="Auris Kernel"
                url="/micro-os/kernel"
                title="The most urgent thread always runs"
                text="Threads with fixed priorities, and everything they need to work together, in a kernel that never allocates memory."
              >
                <KernelPicture />
              </Module>
              <Module
                name="CLI"
                url="/micro-os/cli"
                title="One command from idea to board"
                text="Create a project, build it, write it to the board and watch it run. If something is missing, auris doctor says how to fix it."
              >
                <CliPicture />
              </Module>
              <Module
                name="Auris OTA"
                url="/micro-os/ota"
                title="A new version has to prove itself"
                text="Two slots, and one trial for each update. If it fails, the last good version comes back."
              >
                <OtaPicture />
              </Module>
              <Module
                name="Auris Connect"
                url="/micro-os/connect"
                title="Next: talk to a phone"
                text="An iPhone has paired with an example and stayed connected for an hour. Your own program can use Bluetooth too, but no release has that yet."
                note="In development"
              >
                <ConnectPicture />
              </Module>
              <Ecosystem />
            </div>
          </Section>

          <Section
            title="From an idea to a running device"
            text={
              <>
                Watch a project from its first command to its first signal, with a button and a lamp.
                The drivers pass their tests with simulated parts, and not with real ones yet.{' '}
                <Link to="/micro-os/cli">Try the command yourself</Link>
              </>
            }
          >
            <CliScene />
          </Section>

          <Section
            title="Layers with clear bridges"
            text="Your program sees only the top, and the kernel knows no chip. Choose a layer to see what is in it, or see how the layers work together."
          >
            <SystemLayers chip />
          </Section>

          <Boards />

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
              {numbers.map(([value, text]) => (
                <div key={value}>
                  <dt>{value}</dt>
                  <dd>{text}</dd>
                </div>
              ))}
            </dl>
          </Section>

          <Section
            id="profiles"
            title="One family, five sizes"
            text={
              <>
                A profile is a budget for the whole flash. Nano, Lite and Micro work today, on the
                first board. <Link to="/micro-os#family">See the family</Link>
              </>
            }
          >
            <ProfilePanel />
          </Section>

          <Section
            title="Do you use another system?"
            text="There are good ones, and most can do more than Auris today. Choose yours to see the two side by side."
          >
            <Rivals />
          </Section>

          <section className="au-closing">
            <h2>Start with one thread.</h2>
            <p>One line will install the auris command on macOS and Linux.</p>
            <Command />
            <p className="au-closing-note">
              It works from the first normal release on. {' '}
              <Link to="/install">All ways to install</Link>
            </p>
            <div className="flex flex-wrap justify-center gap-3">
              <Link to="/docs/quick-start" className="au-button" data-primary>
                Quick start
              </Link>
              <a href={repository} className="au-button">
                View on GitHub
              </a>
            </div>
          </section>
        </div>
        <BoardLanes root={board} outlets={outlets} />
      </div>
    </SiteLayout>
  );
}
