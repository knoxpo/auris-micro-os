import { ArrowUpRight, Check, Star } from 'lucide-react';
import { useState } from 'react';
import { Link, useSearchParams } from 'react-router';
import { checked, ecosystem, kernel, leads, others, systems, type Verdict, verdict } from './compare';
import { comparePage } from './products';
import { Points, Section, SiteLayout, Today, Traces } from './product';
import { repository } from './products';

type System = (typeof systems)[number];

/** The system beside Auris. It is in the address, so that a link can choose it. */
function useSystem() {
  const [search, setSearch] = useSearchParams();
  const system: System = systems.find(({ id }) => id === search.get('with')) ?? systems[0];
  const choose = (id: string) => setSearch({ with: id }, { replace: true, preventScrollReset: true });
  return [system, choose] as const;
}

/** Auris and one other system, as two boards that are plugged together. */
function SideBySide({ system, choose }: { system: System; choose: (id: string) => void }) {
  const sides = [
    {
      name: 'Auris',
      what: 'A small real-time system in Rust, with a kernel and a bootloader of its own. It runs on one chip so far, the ESP32.',
      title: 'What Auris does differently',
      items: system.auris,
      when: system.us,
    },
    {
      name: system.name,
      what: system.what,
      title: `Where ${system.name} is ahead`,
      items: system.ahead,
      when: system.them,
    },
  ];
  return (
    <div className="au-versus">
      <div className="au-versus-choices" role="group" aria-label="Compare Auris with">
        {systems.map(({ id, name, kind }) => (
          <button key={id} type="button" aria-pressed={id === system.id} onClick={() => choose(id)}>
            <strong>{name}</strong>
            <span>{kind}</span>
          </button>
        ))}
      </div>
      <div className="au-versus-sides" role="status">
        {sides.map(({ name, what, title, items, when }) => (
          <article key={title} className="au-dark">
            <h2>{name}</h2>
            <p>{what}</p>
            <h3>{title}</h3>
            <ul>
              {items.map((item) => (
                <li key={item}>
                  <Check aria-hidden="true" />
                  {item}
                </li>
              ))}
            </ul>
            <p className="au-versus-take">
              <strong>Take {name} if</strong> {when}
            </p>
          </article>
        ))}
        <span className="au-versus-plug" aria-hidden="true">
          <i />
          <i />
          <i />
          <i />
        </span>
      </div>
      <Tally system={system} />
    </div>
  );
}

const groups = [
  { title: 'The kernel', text: 'Who runs, who waits, and what a mistake leads to', rows: kernel },
  { title: 'Everything around it', text: 'Hardware, radio, updates and tools', rows: ecosystem },
];

/** The badge of the better one. */
const Best = () => (
  <span className="au-best">
    <Star aria-hidden="true" />
    <span className="sr-only">Better: </span>
  </span>
);

/** How many stars each one has, for each area. */
function Tally({ system }: { system: System }) {
  const at = systems.indexOf(system);
  return (
    <div className="au-tally">
      {groups.map(({ title, rows }) => {
        const count = (which: Verdict) => rows.filter((row) => verdict(row, at) === which).length;
        const parts = [
          ['auris', 'Auris', count('auris')],
          ['even', 'Even', count('even')],
          ['other', system.name, count('other')],
        ] as const;
        return (
          <section key={title}>
            <h3>{title}</h3>
            <div className="au-tally-bar" aria-hidden="true">
              {parts.map(([who, , size]) => size > 0 && <i key={who} data-who={who} style={{ flexGrow: size }} />)}
            </div>
            <ul>
              {parts.map(([who, label, size]) => (
                <li key={who} data-who={who}>
                  {label} {who !== 'even' && <Star aria-label="stars" />}
                  <strong>{size}</strong>
                </li>
              ))}
            </ul>
          </section>
        );
      })}
    </div>
  );
}

/**
 * Every point, for Auris and the chosen system, or for all of them. The roles are written out,
 * because on a phone the rows are laid out as a grid, and a browser may then forget the table.
 */
function Table({ system, all }: { system: System; all: boolean }) {
  const at = systems.indexOf(system);
  const shown = all ? systems.map((_, i) => i + 1) : [at + 1];
  return (
    <div
      className="au-compared au-compared-systems"
      data-all={all || undefined}
      tabIndex={0}
      role="region"
      aria-label={all ? 'All systems, point by point' : `Auris and ${system.name}, point by point`}
    >
      <table role="table">
        <thead role="rowgroup">
          <tr role="row">
            <td role="cell" />
            <th scope="col" role="columnheader">Auris</th>
            {shown.map((cell) => (
              <th key={cell} scope="col" role="columnheader">
                {systems[cell - 1].name}
              </th>
            ))}
          </tr>
        </thead>
        {groups.map(({ title, text, rows }) => (
          <tbody key={title} role="rowgroup">
            <tr className="au-compared-group" role="row">
              <th scope="rowgroup" colSpan={shown.length + 2} role="rowheader">
                <span>
                  {title} <small>{text}</small>
                </span>
              </th>
            </tr>
            {rows.map((row) => {
              const result = verdict(row, at);
              const better = (cell: number) => (all ? leads(row, cell) : result === (cell ? 'other' : 'auris'));
              return (
                <tr key={row.what} role="row">
                  <th scope="row" role="rowheader">
                    {row.what}
                    {!all && <small>{row.why}</small>}
                  </th>
                  {[0, ...shown].map((cell) => (
                    <td key={cell} role="cell" data-ahead={better(cell) || undefined}>
                      {better(cell) && <Best />}
                      {row.cells[cell]}
                    </td>
                  ))}
                </tr>
              );
            })}
          </tbody>
        ))}
      </table>
    </div>
  );
}

export default function Compare() {
  const [system, choose] = useSystem();
  const [all, setAll] = useState(false);
  return (
    <SiteLayout title={comparePage.title}>
      <section className="au-product" data-wide>
        <Traces />
        <div className="au-wide">
          <div className="au-product-text">
            <h1>How Auris compares.</h1>
            <p>
              There are good systems for small devices already, and most can do more than Auris today. Choose
              one to see where it is ahead, and what Auris does differently.
            </p>
          </div>
          <SideBySide system={system} choose={choose} />
        </div>
      </section>
      <div className="au-wide au-sections">
        <Section
          title="Point by point"
          text={
            <>
              <Best /> marks the better one on each point, by what a program can use today. No star means that they
              are even, that it is up to you, or that a project does not say. The stars are our own judgement.
            </>
          }
        >
          <div className="min-w-0">
            <div className="au-compared-choices" role="group" aria-label="Show beside Auris">
              {systems.map(({ id, name }) => (
                <button
                  key={id}
                  type="button"
                  aria-pressed={!all && id === system.id}
                  onClick={() => {
                    setAll(false);
                    choose(id);
                  }}
                >
                  {name}
                </button>
              ))}
              <button type="button" aria-pressed={all} onClick={() => setAll(true)}>
                All of them
              </button>
            </div>
            <Table system={system} all={all} />
            <p className="faint mt-4">
              There are no speeds here: we measured only Auris, and numbers from different boards and settings
              would not be a fair comparison.
            </p>
          </div>
        </Section>

        <Section
          title="What Auris puts first"
          text="Some of the others have one or another of these too. Auris is built around having them together."
        >
          <Points
            points={[
              {
                title: 'Mistakes that do not compile',
                text: 'Waiting in an interrupt handler is an error in the build, not a fault on the device.',
                url: '/docs/kernel/interrupts',
              },
              {
                title: 'Boards that are checked',
                text: 'The build reads what is wired to which pin, and refuses what cannot work.',
                url: '/docs/boards/checks',
              },
              {
                title: 'Failures that explain themselves',
                text: 'A record survives the reset, and says which thread failed and why.',
                url: '/docs/kernel/crash-records',
              },
            ]}
          />
        </Section>

        <Today
          works={[
            'Kernel, bootloader, crash records and the auris command, on one ESP32 board',
            'An update by cable that goes back if the new version fails',
            'Bluetooth in an example, with an iPhone connected for an hour',
          ]}
          tested={[
            'Signed updates by cable, and settings that last',
            'The smaller variants Nano and Lite',
          ]}
          planned={[
            'A normal release, and use in any product',
            'A second chip. The kernel builds for RISC-V, but has not run on such a chip',
            'Wi-Fi, updates by radio, a signed start and the second core',
            'The 24-hour stress test. The longest run so far took 30 minutes',
          ]}
        />

        <Section title="Others worth a look" text="Four more that go their own way.">
          <ul className="au-points" data-count="4">
            {others.map(({ name, url, text }) => (
              <li key={url}>
                <a href={url}>
                  <h3>{name}</h3>
                  <p>{text}</p>
                  <span className="au-more">
                    Visit <ArrowUpRight />
                  </span>
                </a>
              </li>
            ))}
          </ul>
        </Section>

        <Section
          title="Where this comes from"
          text={
            <>
              Read on {checked}, in the pages and the code of each project. They change, and we can be wrong.{' '}
              <a href={`${repository}/issues`}>Tell us what to correct</a>
            </>
          }
        >
          <dl className="au-sources">
            {systems.map(({ id, name, sources }) => (
              <div key={id}>
                <dt>{name}</dt>
                {sources.map(([label, url]) => (
                  <dd key={url}>
                    <a href={url}>{label}</a>
                  </dd>
                ))}
              </div>
            ))}
          </dl>
        </Section>

        <section className="au-closing">
          <h2>See for yourself.</h2>
          <p>Try the auris command in the browser, or put a first program on your board.</p>
          <div className="mt-2 flex flex-wrap justify-center gap-3">
            <Link to="/docs/quick-start" className="au-button" data-primary>
              Get started
            </Link>
            <Link to="/micro-os/cli" className="au-button">
              Try the command
            </Link>
          </div>
        </section>
      </div>
    </SiteLayout>
  );
}
