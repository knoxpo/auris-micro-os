import { HomeLayout } from 'fumadocs-ui/layouts/home';
import { ArrowRight, Check, Copy } from 'lucide-react';
import { type ReactNode, useEffect, useState } from 'react';
import { Link } from 'react-router';
import { Hero } from './hero';
import { ModuleMark } from './marks';
import { ProfilePanel } from './profiles';
import { Footer, Logo, repository } from './site';

function Section({
  id,
  title,
  text,
  children,
}: {
  id?: string;
  title: string;
  text: ReactNode;
  children: ReactNode;
}) {
  return (
    <section id={id} className="au-section">
      <header>
        <h2>{title}</h2>
        <p>{text}</p>
      </header>
      {children}
    </section>
  );
}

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
  target      esp32-wroom-32
  program     81 of 704 KiB
  bootloader  23 KiB
Wrote device 0.1.0 to /dev/cu.usbserial-0001 and restarted the board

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

const start: Array<[title: string, text: string, url: string]> = [
  ['Power on', "The chip's ROM loads the Auris bootloader.", '/docs/how-it-works'],
  ['Check', 'It checks every byte of your program, and picks a slot.', '/docs/ota/slots'],
  ['Set up', 'Stack, vectors, 240 MHz, and a clock in microseconds.', '/docs/esp32/start-up'],
  ['Run', 'The kernel starts your threads, the most urgent first.', '/docs/kernel/threads'],
];

const numbers = [
  ['4.0 µs', 'from one thread to the next'],
  ['5.2 µs', 'from an interrupt to the waiting thread, on an idle system'],
  ['3.3 KiB', 'of memory for the kernel, without stacks'],
];

const command = 'git clone https://github.com/knoxpo/auris-micro-os.git';

function Command() {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    await navigator.clipboard.writeText(command);
    setCopied(true);
    setTimeout(() => setCopied(false), 1600);
  };
  return (
    <button type="button" className="au-command" onClick={copy} aria-label={`Copy: ${command}`}>
      <span aria-hidden="true">$</span>
      <code>{command}</code>
      {copied ? <Check /> : <Copy />}
    </button>
  );
}

export function Home() {
  useEffect(() => {
    document.title = 'Auris Micro OS: build closer to hardware';
  }, []);
  return (
    <HomeLayout
      nav={{ title: <Logo />, url: '/' }}
      links={[
        { text: 'Docs', url: '/docs' },
        { text: 'CLI', url: '/docs/cli' },
        { text: 'Profiles', url: '/docs/boards/profiles' },
        { text: 'Status', url: '/docs/status' },
      ]}
      githubUrl={repository}
    >
      <Hero />

      <div className="au-wide au-sections">
        <Section
          title="One system, four parts"
          text="Everything between your code and the chip, made to work together."
        >
          <div className="au-modules">
            <Module
              name="Auris Micro OS"
              url="/docs"
              title="The most urgent thread always runs"
              text="Threads with fixed priorities, and everything they need to work together, in a kernel that never allocates memory."
            >
              <KernelPicture />
            </Module>
            <Module
              name="CLI"
              url="/docs/cli"
              title="One command from idea to board"
              text="Create a project, build it, write it to the board and watch it run. If something is missing, auris doctor says how to fix it."
            >
              <CliPicture />
            </Module>
            <Module
              name="Auris OTA"
              url="/docs/ota"
              title="A new version has to prove itself"
              text="Two slots, and one trial for each update. If it fails, the last good version comes back."
            >
              <OtaPicture />
            </Module>
            <Module
              name="Auris Connect"
              url="/docs/connect"
              title="Next: talk to a phone"
              text="The groundwork for Bluetooth is there. Connections do not work yet."
              note="In development"
            >
              <ConnectPicture />
            </Module>
          </div>
        </Section>

        <Section
          title="From power-on to your code"
          text="No Espressif package runs in between. Each step is part of Auris, and documented."
        >
          <ol className="au-path">
            {start.map(([title, text, url]) => (
              <li key={title}>
                <Link to={url}>
                  <h3>{title}</h3>
                  <p>{text}</p>
                </Link>
              </li>
            ))}
          </ol>
        </Section>

        <Section
          title="Measured on the board"
          text={
            <>
              An ESP32 at 240 MHz, with one core. The times hold for 99 of 100 samples.{' '}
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
              A profile is a planned budget for the whole flash. Micro comes first, and the others are
              on the roadmap. <Link to="/docs/boards/profiles">About profiles</Link>
            </>
          }
        >
          <ProfilePanel />
        </Section>

        <section className="au-closing">
          <h2>Start with one thread.</h2>
          <p>Three steps take you from the repository to a program on your board.</p>
          <Command />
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
      <Footer />
    </HomeLayout>
  );
}
