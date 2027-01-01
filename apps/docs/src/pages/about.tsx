import { Link } from 'react-router';
import { Meaning, reasons, Words } from '@/components/name';
import { Section, SiteLayout, Traces } from '@/components/product';
import { promises, support, tickets } from '@/data/about';
import { aboutPage, repository, roadmapPage } from '@/data/products';
import { count, journey, type Phase, stateOf } from '@/data/roadmap';

const stateText = { Done: 'Done', Partly: 'In progress', Planned: 'Planned' };

/** The name, one contact for each letter. */
function Letters() {
  return (
    <div className="au-dark">
      <p className="au-dark-title">
        <span>What the letters mean</span>
      </p>
      <ul className="au-letters">
        {['Adaptive', 'Unified', 'Runtime', 'for', 'Integrated', 'Systems'].map((word) => (
          <li key={word} data-small={word === 'for' || undefined}>
            {word !== 'for' && <b aria-hidden="true">{word[0]}</b>}
            <span>{word}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** Each promise of the vision, with the phases that build it. */
function Plan({ phases }: { phases: Phase[] }) {
  return (
    <ul className="au-plan">
      {promises.map((promise) => (
        <li key={promise.title}>
          <h3>{promise.title}</h3>
          <dl>
            <div>
              <dt>Today</dt>
              <dd>{promise.today}</dd>
            </div>
            <div>
              <dt>Next</dt>
              <dd>{promise.next}</dd>
            </div>
          </dl>
          <ol aria-label="Phases of the roadmap">
            {phases
              .filter(({ id }) => promise.phases.some((entry) => entry === id))
              .map((phase) => (
                <li key={phase.id} data-state={stateOf(phase)}>
                  <strong>{journey.find(({ id }) => id === phase.id)?.name}</strong>
                  <span>
                    {/^M\d/.test(phase.id) && `${phase.id} · `}
                    {stateText[stateOf(phase)]}
                    {stateOf(phase) === 'Partly' && `, ${count(phase.items, 'Done')} of ${phase.items.length}`}
                  </span>
                </li>
              ))}
          </ol>
        </li>
      ))}
    </ul>
  );
}

export default function About({ phases }: { phases: Phase[] }) {
  return (
    <SiteLayout title={aboutPage.title}>
      <section className="au-product">
        <Traces />
        <div className="au-wide">
          <div className="au-product-text">
            <h1>Small devices you can rely on.</h1>
            <p>
              Auris is an open research project. We build the system below a product once and test it hard, so that
              each team can give its time to the product itself.
            </p>
            <div className="flex flex-wrap gap-3">
              <Link to="/docs/contributing" className="au-button" data-primary>
                Contribute
              </Link>
              <a href="#support" className="au-button">
                Support the project
              </a>
            </div>
          </div>
          <Letters />
        </div>
      </section>
      <div className="au-wide au-sections">
        <Section title="Vision and mission" text="What we want to be true one day, and our part in it.">
          <dl className="au-panels au-facts" data-count="3">
            {reasons.map(([title, text]) => (
              <div key={title}>
                <dt>{title}</dt>
                <dd>{text}</dd>
              </div>
            ))}
          </dl>
        </Section>

        <Section title="How the name comes together" text={<Meaning />}>
          <div className="au-name" data-powered>
            <Words />
          </div>
        </Section>

        <Section
          title="From the vision to the work"
          text={
            <>
              Each promise leads to phases of the <Link to={roadmapPage.url}>roadmap</Link>. A phase is done only when
              tests have shown every item in it.
            </>
          }
        >
          <Plan phases={phases} />
        </Section>

        <Section
          title="Whose vision it is"
          text={
            <>
              <a href="https://www.linkedin.com/in/nhathiwala">Nayan Hathiwala</a> started Auris at{' '}
              <a href="https://knoxpo.com">Knoxpo Solutions</a> in India. The vision began there, and the work is open
              to everyone.
            </>
          }
        >
          <dl className="au-panels au-facts" data-count="3">
            {[
              ['We show it first', 'An item is ticked only when a test has shown it. What is only planned is marked as planned.'],
              ['We work in the open', 'The code, the measurements and the tickets are on GitHub, with the faults that we find.'],
              ['Your work stays yours', 'Auris is under the MPL-2.0. A program that you write on top of it can have any licence.'],
            ].map(([title, text]) => (
              <div key={title}>
                <dt>{title}</dt>
                <dd>{text}</dd>
              </div>
            ))}
          </dl>
        </Section>

        <Section title="Take part" text="Auris grows with the people who build it, test it and support it.">
          <div className="au-panels au-take" data-count="2">
            <div>
              <h3>Contribute to the code</h3>
              <p>
                Correct a word, improve the auris command, or write a driver. Many changes need no board. Each ticket
                says what to do and how to test it.
              </p>
              <div className="flex flex-wrap gap-3">
                <a href={tickets} className="au-button" data-primary>
                  Pick a ticket
                </a>
                <Link to="/docs/contributing" className="au-button">
                  How it works
                </Link>
              </div>
            </div>
            <div id="support">
              <h3>
                Donate to the research {!support.open && <span className="au-chip">Not open yet</span>}
              </h3>
              <p>
                Tests on real hardware are what is missing most: a second board for secure boot, and real parts for
                the test bench.{' '}
                {support.open
                  ? 'You can support this work through GitHub Sponsors.'
                  : 'Donations will go through GitHub Sponsors. Until they open, a star helps others to find Auris.'}
              </p>
              <div className="flex flex-wrap gap-3">
                <a href={support.open ? support.url : repository} className="au-button" data-primary={support.open || undefined}>
                  {support.open ? 'Donate on GitHub Sponsors' : 'Star Auris on GitHub'}
                </a>
              </div>
            </div>
          </div>
        </Section>
      </div>
    </SiteLayout>
  );
}
