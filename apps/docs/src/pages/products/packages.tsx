import { useState } from 'react';
import { Link } from 'react-router';
import { Snippet } from '@/components/code';
import { Points, ProductPage, Section, Steps, Today } from '@/components/product';

const kinds = [
  {
    name: 'Drivers',
    what: 'Teach your program to talk to a part.',
    ideas: ['A display', 'A motor controller', 'A gas sensor'],
  },
  {
    name: 'Libraries',
    what: 'Do one job well, on any board.',
    ideas: ['Smooth a noisy signal', 'Keep a value at its target', 'Pack data for sending'],
  },
  {
    name: 'App parts',
    what: 'Bring a whole piece of a product, ready to change.',
    ideas: ['A settings menu', 'A schedule for the week', 'An alarm that repeats'],
  },
];

/** Three kinds of package that go into one program. The reader chooses one to see what it is for. */
function Kinds() {
  const [at, setAt] = useState(0);
  const chosen = kinds[at];
  return (
    <div className="au-dark au-kinds">
      <p className="au-dark-title">
        <span>What a package can be</span>
        <span className="au-soon">Planned</span>
      </p>
      <div className="au-choices" role="group" aria-label="Kinds of package">
        {kinds.map(({ name }, i) => (
          <button key={name} type="button" aria-pressed={i === at} onClick={() => setAt(i)}>
            {name}
          </button>
        ))}
      </div>
      <svg viewBox="0 0 480 84" aria-hidden="true">
        {[80, 240, 400].map((x, i) => {
          const end = 240 + (i - 1) * 28;
          const path = i === 1 ? 'M240 0V84' : `M${x} 0V22L${x + (i ? -20 : 20)} 42H${end + (i ? 20 : -20)}L${end} 62V84`;
          return <path key={x} d={path} data-on={i === at || undefined} />;
        })}
      </svg>
      <p className="au-kinds-program">Your program</p>
      <div className="au-kinds-text" role="status">
        <p>
          <strong>{chosen.what}</strong>
        </p>
        <ul>
          {chosen.ideas.map((idea) => (
            <li key={idea}>{idea}</li>
          ))}
        </ul>
      </div>
      <p className="faint">Ideas of what could be built. None of these exists yet.</p>
    </div>
  );
}

export default function Packages() {
  return (
    <ProductPage
      name="Auris Packages"
      chip="In development"
      headline="Build on what is already there."
      lead="A package brings a driver or a library into your project. auris add installs one, but no package is published yet."
      start={['Start with the auris package', '/docs/sdk/package']}
      hero={<Kinds />}
      closing={{
        title: 'Start with one package.',
        text: 'It is called auris, and it is all that a program needs today.',
      }}
    >
      <Section
        title="What you can build on today"
        text={
          <>
            An Auris project is a Cargo project. So a Rust library that needs neither an operating system nor
            a heap can go into it like into any other, as heapless does here.{' '}
            <Link to="/docs/cli/first-project">What is in a project</Link>
          </>
        }
      >
        <Snippet name="dependency" title="Cargo.toml" />
      </Section>

      <Section
        title="The build already looks inside"
        text="Code from others has to fit a small device, and should not bring surprises. The build checks that today, whoever wrote the code."
      >
        <Points
          points={[
            {
              title: 'What it costs',
              text: 'After each build, a report shows how much flash and memory the program takes, and which parts are the largest.',
              url: '/docs/cli/build-report',
            },
            {
              title: 'What it brings along',
              text: 'If a package brings a radio, the ADC, updates or battery code that you did not ask for, the build stops and names it.',
              url: '/docs/cli/optional-code',
            },
            {
              title: 'What it is wired to',
              text: 'Two devices on one pin, or a part on a pin that cannot do the job, are found before the program runs.',
              url: '/docs/boards/checks',
            },
          ]}
        />
      </Section>

      <Section
        chip="In development"
        title="From a driver to an ecosystem"
        text="The order of the roadmap. Each step is useful alone, and the next one builds on it."
      >
        <Steps
          steps={[
            {
              state: 'Works',
              title: 'A package describes itself',
              text: 'What it is and what it needs, in a form that the auris command can read and check.',
            },
            {
              state: 'Partly',
              title: 'Marketplaces',
              text: 'auris publish and auris add work with them, tried on one Mac. No package is published yet.',
            },
            {
              state: 'Works',
              title: 'Proved with two drivers',
              text: 'One in Rust and one in C, installed as packages and tested with simulated sensors.',
            },
            {
              state: 'Planned',
              title: 'Open to everyone',
              text: 'A public registry comes after the first version of Auris, with a plan of its own. The Marketplace will show what is in it.',
            },
          ]}
        />
      </Section>

      <Today
        works={[
          'One package, auris, with all that a program needs',
          'Five drivers that come with it',
          'Rust libraries through Cargo',
          'Packages that describe themselves, which the build checks',
          'Drivers written in C',
          'The build report, and the check for code that nobody asked for',
        ]}
        planned={[
          'A published package. auris add and publish are built, and tried on one Mac',
          'A marketplace on GitHub that a second computer uses',
        ]}
      />
    </ProductPage>
  );
}
