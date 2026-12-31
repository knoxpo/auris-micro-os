import { useState } from 'react';
import { Link } from 'react-router';
import { Snippet } from '../code';
import CliEmulator from '../demos/cli-emulator';
import { Points, ProductPage, Section, Today } from '../product';
import { budgets } from '../snippets';

const kib = (bytes: number) => Math.ceil(bytes / 1024);

/** A program that grows until the build refuses it. */
function Budget() {
  const [program, ...rest] = budgets;
  const [size, setSize] = useState(kib(program.bytes));
  const limit = kib(program.limit);
  const over = size - limit;
  return (
    <div className="au-budget" data-over={over > 0 || undefined}>
      <div className="au-dark">
        <label htmlFor="au-size">Let your program grow</label>
        <p className="au-budget-size">
          {size} <span>of {limit} KiB</span>
        </p>
        <div className="au-budget-bar" aria-hidden="true">
          <span style={{ width: `${(size / 900) * 100}%` }} />
          <i style={{ left: `${(limit / 900) * 100}%` }} />
        </div>
        <input
          id="au-size"
          type="range"
          min={kib(program.bytes)}
          max="900"
          value={size}
          aria-valuetext={`${size} KiB`}
          onChange={(event) => setSize(event.target.valueAsNumber)}
        />
        <p role="status" className="au-budget-result">
          {over > 0 ? (
            <>
              <strong>Refused.</strong> {over} KiB too big. The build ends with exit code 4 and leaves no
              file that could be flashed.
            </>
          ) : (
            <>
              <strong>It fits.</strong> {-over} KiB left for your code.
            </>
          )}
        </p>
      </div>
      <dl>
        {rest.map(({ name, bytes, limit: most }) => (
          <div key={name}>
            <dt>{name}</dt>
            <dd>
              {bytes.toLocaleString('en')} <span>of {most.toLocaleString('en')} bytes</span>
            </dd>
            <span className="au-budget-bar" aria-hidden="true">
              <span style={{ width: `${(bytes / most) * 100}%` }} />
            </span>
          </div>
        ))}
        <p className="faint">The build report of a new project, from the real command.</p>
      </dl>
    </div>
  );
}

const codes = [
  ['0', 'Success'],
  ['1', 'Failed'],
  ['2', 'Wrong usage'],
  ['3', 'The board was not found or does not answer'],
  ['4', 'Too big for its place'],
  ['130', 'You cancelled a question'],
];

export default function Cli() {
  return (
    <ProductPage
      name="CLI"
      headline="One command, from idea to board."
      lead="auris creates your project, builds it, writes it to the board and shows what it prints. This one runs in your browser, with a board that you may break."
      start={['Create a first project', '/docs/cli/first-project']}
      wide
      hero={<CliEmulator />}
      closing={{
        title: 'Your board is one command away.',
        text: 'Build the command from the repository, and let it create a project.',
      }}
    >
      <Section
        title="It takes you all the way"
        text="Each command does one step, checks it, and tells you what comes next."
      >
        <Points
          points={[
            {
              title: <code>auris setup</code>,
              text: 'Shows which tools are missing and how big they are, and installs them if you say yes.',
              url: '/docs/cli/setup',
            },
            {
              title: <code>auris new</code>,
              text: 'A project that builds, with its settings, a board file and a first thread that prints.',
              url: '/docs/cli/new',
            },
            {
              title: <code>auris build</code>,
              text: 'Compiles and checks your program, and reports what takes flash and memory, and why.',
              url: '/docs/cli/build',
            },
            {
              title: <code>auris flash</code>,
              text: 'Builds, writes and restarts. It names what it writes and what it leaves alone.',
              url: '/docs/cli/flash',
            },
            {
              title: <code>auris monitor</code>,
              text: 'Restarts the board and shows what it prints, until you stop it.',
              url: '/docs/cli/monitor',
            },
            {
              title: <code>auris doctor</code>,
              text: 'Checks your tools and your project. If something is missing, it says how to fix it.',
              url: '/docs/cli/doctor',
            },
          ]}
        />
      </Section>

      <Section
        title="Too big is an error, not a surprise"
        text={
          <>
            Every build is measured against the room on the device. Drag the program past its limit and see
            what happens. <Link to="/docs/cli/build-report">About the build report</Link>
          </>
        }
      >
        <Budget />
      </Section>

      <Section
        title="Scripts can use it too"
        text={
          <>
            With --json, every command prints its result as JSON and never asks a question.{' '}
            <Link to="/docs/cli">About scripts</Link>
          </>
        }
      >
        <div className="au-code">
          <Snippet name="report" title="auris build --json, in part" />
          <dl className="au-codes">
            {codes.map(([code, text]) => (
              <div key={code}>
                <dt>{code}</dt>
                <dd>{text}</dd>
              </div>
            ))}
          </dl>
        </div>
      </Section>

      <Today
        works={[
          'setup, new, build, flash, monitor and doctor',
          'The menu, the questions, completion, the full screen and the build report',
          'Macs with Apple silicon, and the first board, an ESP32',
          'On Linux and Windows x64: setup, new, build and doctor, on GitHub’s computers',
          'Projects for Nano, Lite and Micro',
          'ota key, sign and install: signed updates to a program that runs',
          'ota recover, for a device on which nothing starts, and inspect for its crash records',
          'test and bench on the board',
          'shell, time set, and inspect tasks and power, on a program that runs',
          'add, publish and marketplace, tried on one Mac',
          'tools, for several versions side by side, tried with copies of one compiler',
        ]}
        planned={[
          'A release. The installer is written, but you build the command from the repository',
          'A board on Linux or Windows',
          'Updates by radio',
        ]}
      />
    </ProductPage>
  );
}
