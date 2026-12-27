import { useState } from 'react';
import { Link } from 'react-router';
import data from '../cli-data.json';
import CliEmulator from '../demos/cli-emulator';
import { Points, ProductPage, Section, Today } from '../product';

/** The budgets of a new project, as the real command reported them. */
const budgets = [...data.report.split('\n\n')[0].matchAll(/^ {2}(\S.*?) +(\d+) +(\d+) +\d+$/gm)].map(
  ([, name, bytes, limit]) => ({ name, bytes: Number(bytes), limit: Number(limit) }),
);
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
              title: <code>auris new</code>,
              text: 'A project that builds, with its settings, a board file and a first thread that prints.',
              url: '/docs/cli/new',
            },
            {
              title: <code>auris build</code>,
              text: 'Compiles your program and its bootloader, and checks both, without a board.',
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
            {
              title: 'The build report',
              text: 'Every stack, every package and the largest functions, with what they take.',
              url: '/docs/cli/build-report',
            },
          ]}
        />
      </Section>

      <Section
        title="Too big is an error, not a surprise"
        text="Every build is measured against the room on the device. Drag the program past its limit and see what happens."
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
          <pre className="au-dark">
            <code>{`$ auris build --json

"budgets": [
  {
    "name": "program",
    "bytes": ${budgets[0].bytes},
    "limit_bytes": ${budgets[0].limit},
    "ok": true
  },
  …`}</code>
          </pre>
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
          'new, build, flash, monitor and doctor',
          'Macs with Apple silicon, and the ESP32',
          'On the branch phase/3-boards-and-sdk, not in main yet: the menu, the questions, completion, setup, the full screen and the build report',
        ]}
        planned={[
          'An installer. You build the command from the repository',
          'Linux, Windows and Macs with Intel',
          'Writing to slot B, and updates by radio',
        ]}
      />
    </ProductPage>
  );
}
