import { Check, Circle, CircleDashed } from 'lucide-react';
import { Fragment, type RefObject, useEffect, useRef, useState } from 'react';
import { Link, useSearchParams } from 'react-router';
import { GrowingMark } from './growing-mark';
import { SiteLayout, Traces } from './product';
import { repository, roadmapPage } from './products';
import { count, type ItemState, journey, type Phase, stateOf } from './roadmap';

const source = `${repository}/blob/main/docs/roadmap.md`;
const icons = { Done: Check, Partly: CircleDashed, Planned: Circle };
const words: Record<ItemState, string> = { Done: 'Done', Partly: 'In progress', Planned: 'Planned' };

/** How far below the top of its row a branch leaves the bus. `.au-journey-branch` starts 56 px down. */
const junction = 66;

/** Where the reader is: the middle of the window. */
const readingLine = () => innerHeight / 2;
const cardsOf = (timeline: HTMLElement) => [...timeline.querySelectorAll<HTMLElement>('li[data-phase]')];
const middleOf = (element: HTMLElement) => {
  const { top, height } = element.getBoundingClientRect();
  return top + height / 2;
};

/** The place in the journey at the reading line, between the two cards around it. Works in both orders. */
function placeAt(timeline: HTMLElement) {
  const line = readingLine();
  let before: [y: number, phase: number] | undefined;
  for (const card of cardsOf(timeline)) {
    const here: [number, number] = [middleOf(card), Number(card.dataset.phase)];
    if (here[0] >= line) {
      if (!before) return here[1];
      return before[1] + ((here[1] - before[1]) * (line - before[0])) / (here[0] - before[0]);
    }
    before = here;
  }
  return before?.[1] ?? 0;
}

/** Auris itself. It stays at the reading line, so it travels along the traces while the reader scrolls. */
function Traveller({ timeline, planned }: { timeline: RefObject<HTMLDivElement | null>; planned: number }) {
  const [position, setPosition] = useState(0);
  useEffect(() => {
    const element = timeline.current;
    if (!element) return;
    const still = matchMedia('(prefers-reduced-motion: reduce)');
    let frame = 0;
    let place = placeAt(element);
    /** Light runs to the reading line. Where it meets a branch, the branch and its card get power. */
    const show = () => {
      const line = readingLine();
      for (const row of element.querySelectorAll<HTMLElement>('ol > li')) {
        const { top, height } = row.getBoundingClientRect();
        row.style.setProperty('--lit', String(Math.min(1, Math.max(0, (line - top) / height))));
        if (top < innerHeight * 0.82) row.dataset.seen = '';
        row.toggleAttribute('data-powered', top + junction <= line);
      }
    };
    let last = 0;
    const move = (now: number) => {
      const goal = placeAt(element);
      if (still.matches) place = Math.round(goal);
      else place = Math.abs(goal - place) < 0.002 ? goal : place + (goal - place) * (1 - Math.exp(-Math.min(now - last, 100) / 110));
      last = now;
      setPosition(place);
      show();
      frame = still.matches || place === goal ? 0 : requestAnimationFrame(move);
    };
    const wake = () => {
      if (frame) return;
      last = performance.now();
      frame = requestAnimationFrame(move);
    };
    wake();
    addEventListener('scroll', wake, { passive: true });
    still.addEventListener('change', wake);
    // The window, an opened list and another order all change its size or the places of the cards.
    const size = new ResizeObserver(wake);
    size.observe(element);
    size.observe(document.documentElement);
    return () => {
      cancelAnimationFrame(frame);
      removeEventListener('scroll', wake);
      still.removeEventListener('change', wake);
      size.disconnect();
    };
  }, [timeline]);
  const now = journey[Math.round(position)];
  return (
    <>
      <GrowingMark position={position} planned={planned} />
      {/* Shown on a narrow screen, where Auris is not beside the card. */}
      <p>
        <span>{now.id}</span> {now.name}
      </p>
    </>
  );
}

/** Three paths from the outer trace of the bus to the contact of a card, and the current that runs in them. */
function Branch() {
  const paths = ['M0 2L22 24H94', 'M0 10L22 32H94', 'M0 18L22 40H94'];
  return (
    <svg className="au-journey-branch" viewBox="0 0 110 64" preserveAspectRatio="xMinYMid slice" aria-hidden="true">
      {paths.map((path) => (
        <path key={path} d={path} />
      ))}
      {paths.map((path) => (
        <path key={path} className="current" d={path} pathLength="1" />
      ))}
      <rect x="95" y="17" width="14" height="30" rx="3" />
    </svg>
  );
}

function Card({ phase, index }: { phase: Phase; index: number }) {
  const about = journey[index];
  const state = stateOf(phase);
  const done = count(phase.items, 'Done');
  const partly = count(phase.items, 'Partly');
  const all = phase.items.length;
  return (
    <article className="au-journey-card" aria-labelledby={`phase-${index}`}>
      <p className="au-journey-top">
        <span>{phase.id}</span>
        <span className="au-chip" data-on={state === 'Done' || undefined} data-state={state === 'Partly' ? 'Tested' : undefined}>
          {words[state]}
        </span>
      </p>
      <h2 id={`phase-${index}`}>{about.name}</h2>
      <p>{about.text}</p>
      <p className="au-journey-gear">
        <strong>{state === 'Planned' ? 'I will get' : 'I got'}</strong> {about.gear}
      </p>
      <div className="au-journey-bar" aria-hidden="true">
        <i style={{ width: `${(done / all) * 100}%` }} />
        <i style={{ width: `${(partly / all) * 100}%` }} />
      </div>
      <details>
        <summary>
          {done} of {all} done{partly > 0 && `, ${partly} in progress`}
        </summary>
        <ul>
          {phase.items.map(({ title, state }) => {
            const Icon = icons[state];
            return (
              <li key={title} data-state={state}>
                <Icon aria-hidden="true" />
                <span>
                  <span className="sr-only">{words[state]}: </span>
                  {title}
                </span>
              </li>
            );
          })}
        </ul>
      </details>
      {'main' in about && <p className="faint">In my main version since {about.main}</p>}
    </article>
  );
}

const orders = [
  { id: 'start', label: 'From the start' },
  { id: 'latest', label: 'Latest first' },
];

/** Where Auris is today: one contact for each phase, and what comes next. */
function Today({ phases, planned }: { phases: Phase[]; planned: number }) {
  const items = phases.flatMap(({ items }) => items);
  const next = journey[planned];
  const today = useRef<HTMLDivElement>(null);
  /** While the mouse moves over the opening, Auris and its companions stop what they do and watch it. */
  useEffect(() => {
    const element = today.current;
    const hero = element?.closest<HTMLElement>('.au-journey-hero');
    if (!element || !hero) return;
    const still = matchMedia('(prefers-reduced-motion: reduce)');
    let rest = 0;
    let last = '';
    const carryOn = () => {
      delete element.dataset.watching;
      // The eye starts its round anew, so it has to catch up with the body.
      const [body] = element.querySelector('.whole')?.getAnimations() ?? [];
      for (const look of element.querySelector('.core')?.getAnimations() ?? []) look.currentTime = body?.currentTime ?? 0;
    };
    const watch = ({ pointerType, clientX, clientY }: PointerEvent) => {
      // A browser also sends this when the page moves below a mouse that rests.
      const place = `${clientX} ${clientY}`;
      if (pointerType === 'touch' || still.matches || place === last) return;
      last = place;
      for (const figure of element.querySelectorAll<SVGGElement>('.watcher')) {
        const shell = figure.querySelector('.body, .nano, .lite');
        if (!shell) continue;
        const { left, top, width, height } = shell.getBoundingClientRect();
        const [x, y] = [clientX - left - width / 2, clientY - top - height / 2];
        // The eye goes all the way to the side once the mouse is outside the figure.
        const far = Math.max(Math.hypot(x, y), width / 2);
        figure.style.setProperty('--look-x', (x / far).toFixed(3));
        figure.style.setProperty('--look-y', (y / far).toFixed(3));
      }
      element.dataset.watching = '';
      clearTimeout(rest);
      rest = window.setTimeout(carryOn, 900);
    };
    hero.addEventListener('pointermove', watch);
    return () => {
      hero.removeEventListener('pointermove', watch);
      clearTimeout(rest);
    };
  }, []);
  return (
    <div className="au-journey-today" ref={today}>
      <div className="au-journey-phase">
        <h2>This is me today</h2>
        <p>
          <strong>
            Phase {planned} of {phases.length}
          </strong>
          {next && `Next for me is ${next.id}: ${next.name}`}
        </p>
        <div aria-hidden="true">
          {phases.map((phase, index) => (
            <i key={phase.id} data-state={stateOf(phase)} data-now={index === planned - 1 || undefined} />
          ))}
        </div>
      </div>
      <GrowingMark position={planned - 1} planned={planned} />
      <dl>
        {(['Done', 'Partly', 'Planned'] as const).map((state) => (
          <div key={state} data-state={state}>
            <dt>{words[state]}</dt>
            <dd>{count(items, state)}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

function Journey({ phases, planned, latest, timeline }: {
  phases: Phase[];
  planned: number;
  latest: boolean;
  timeline: RefObject<HTMLDivElement | null>;
}) {
  const rows = phases.map((phase, index) => ({ phase, index }));
  if (latest) rows.reverse();
  const here = (
    <li className="au-journey-here" data-state="Done">
      <span className="au-journey-trace" aria-hidden="true" />
      <p>I am here</p>
    </li>
  );
  return (
    <div className="au-journey" ref={timeline}>
      <div className="au-journey-rail" aria-hidden="true">
        <div>
          <Traveller timeline={timeline} planned={planned} />
        </div>
      </div>
      <ol>
        {rows.map(({ phase, index }) => (
          <Fragment key={phase.id}>
            {!latest && index === planned && here}
            <li data-phase={index} data-side={index % 2 ? 'right' : 'left'} data-state={index < planned ? 'Done' : 'Planned'}>
              <span className="au-journey-trace" aria-hidden="true" />
              <Branch />
              <Card phase={phase} index={index} />
            </li>
            {latest && index === planned && here}
          </Fragment>
        ))}
      </ol>
    </div>
  );
}

export default function Roadmap({ phases }: { phases: Phase[] }) {
  const [search, setSearch] = useSearchParams();
  const latest = search.get('order') === 'latest';
  const timeline = useRef<HTMLDivElement>(null);
  const first = phases.findIndex((phase) => stateOf(phase) === 'Planned');
  const planned = first < 0 ? phases.length : first;
  /** Sets the order, and takes the reader to the first card, which then gets its power. Both orders start at the same place. */
  const start = (id: string) => {
    setSearch(id === 'latest' ? { order: id } : {}, { replace: true, preventScrollReset: true });
    const row = timeline.current?.querySelector('ol > li');
    if (!row) return;
    const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
    const top = row.getBoundingClientRect().top + junction + 24 - readingLine();
    scrollBy({ top, behavior: still ? 'instant' : 'smooth' });
  };
  return (
    <SiteLayout title={roadmapPage.title}>
      <section className="au-product au-journey-hero">
        <Traces />
        <div className="au-wide">
          <div className="au-product-text">
            <h1>I am Auris. Watch me grow.</h1>
            <p>
              I started as a thin wire, and I am growing into a system for real products. Follow my circuit to see
              what I can do, what I am working on, and what comes next. I call an item done only when a test has shown
              it.
            </p>
            <div className="flex flex-wrap gap-3">
              <a href={source} className="au-button" data-primary>
                My full roadmap on GitHub
              </a>
              <Link to="/docs/status" className="au-button">
                Project status
              </Link>
            </div>
          </div>
          <Today phases={phases} planned={planned} />
        </div>
        <div className="au-journey-start">
          <div className="au-wide">
            <p id="roadmap-order">Where should I start my story?</p>
            <div className="au-journey-order" role="group" aria-labelledby="roadmap-order">
              {orders.map(({ id, label }) => (
                <button key={id} type="button" aria-pressed={(id === 'latest') === latest} onClick={() => start(id)}>
                  {label}
                </button>
              ))}
            </div>
            <div className="au-journey-lead" data-state={latest && planned < phases.length ? 'Planned' : 'Done'}>
              <span className="au-journey-trace" aria-hidden="true" />
            </div>
          </div>
        </div>
      </section>
      <div className="au-wide au-sections">
        <Journey phases={phases} planned={planned} latest={latest} timeline={timeline} />
        <section className="au-closing">
          <h2>And after that?</h2>
          <p>
            I want to run on a board with a RISC-V chip, get a mobile SDK, and grow into the bigger sizes Micro Plus and
            Edge. Each gets a plan of its own.
          </p>
          <div className="mt-2 flex flex-wrap justify-center gap-3">
            <a href={source} className="au-button" data-primary>
              My full roadmap on GitHub
            </a>
            <Link to="/docs/contributing" className="au-button">
              Help to build me
            </Link>
          </div>
        </section>
      </div>
    </SiteLayout>
  );
}
