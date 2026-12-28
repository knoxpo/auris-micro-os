import { ArrowUpRight, Check } from 'lucide-react';
import { useState } from 'react';
import { Link } from 'react-router';
import { checked, ecosystem, kernel, others, systems } from './compare';
import { comparePage } from './products';
import { Points, Section, SiteLayout, Today, Traces } from './product';
import { repository } from './products';

/** One system beside Auris: where it is ahead, what Auris does differently, and which to take. */
function SideBySide() {
  const [id, setId] = useState<string>(systems[0].id);
  const system = systems.find((entry) => entry.id === id) ?? systems[0];
  const sides = [
    { title: `Where ${system.name} is ahead`, items: system.ahead, take: system.name, when: system.them },
    { title: 'What Auris does differently', items: system.auris, take: 'Auris', when: system.us },
  ];
  return (
    <div className="au-dark au-versus">
      <p className="au-dark-title">
        <span>Auris beside</span>
      </p>
      <div className="au-choices" role="group" aria-label="Compare Auris with">
        {systems.map(({ id: each, name }) => (
          <button key={each} type="button" aria-pressed={each === id} onClick={() => setId(each)}>
            {name}
          </button>
        ))}
      </div>
      <div role="status">
        <p>{system.what}</p>
        <div className="au-versus-sides">
          {sides.map(({ title, items, take, when }) => (
            <div key={title}>
              <h2>{title}</h2>
              <ul>
                {items.map((item) => (
                  <li key={item}>
                    <Check aria-hidden="true" />
                    {item}
                  </li>
                ))}
              </ul>
              <p>
                <strong>Take {take} if</strong> {when}
              </p>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

function Table({ label, rows }: { label: string; rows: typeof kernel }) {
  return (
    <div className="au-compared au-compared-systems" tabIndex={0} role="region" aria-label={label}>
      <table>
        <thead>
          <tr>
            <td />
            <th scope="col">Auris</th>
            {systems.map(({ id, name }) => (
              <th key={id} scope="col">
                {name}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map(([what, ...cells]) => (
            <tr key={what}>
              <th scope="row">{what}</th>
              {cells.map((cell, i) => (
                <td key={i}>{cell}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export default function Compare() {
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
          <SideBySide />
        </div>
      </section>
      <div className="au-wide au-sections">
        <Section
          title="The kernels, side by side"
          text={
            <>
              Who runs, who waits, and what a mistake leads to.{' '}
              <Link to="/kernel">The kernel of Auris</Link>
            </>
          }
        >
          <Table label="The kernels side by side" rows={kernel} />
          <p className="faint mt-4">
            There are no speeds here: we measured only Auris, and numbers from different boards and settings
            would not be a fair comparison.
          </p>
        </Section>

        <Section
          title="Everything around the kernel"
          text="Hardware, radio, updates and tools. This is where Auris is youngest, and the others have had years."
        >
          <Table label="The ecosystems side by side" rows={ecosystem} />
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
          planned={[
            'A normal release, and use in any product',
            'A second chip. The kernel builds for RISC-V, but has not run on such a chip',
            'Wi-Fi, updates by radio, signed images and the second core',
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
      </div>
    </SiteLayout>
  );
}
