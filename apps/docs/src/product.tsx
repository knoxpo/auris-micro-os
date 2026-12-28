import { HomeLayout } from 'fumadocs-ui/layouts/home';
import { ArrowRight, Check, Circle, Copy } from 'lucide-react';
import { type ReactNode, useEffect, useState } from 'react';
import { Link } from 'react-router';
import { ModuleMark } from './marks';
import { domains, type ProductName, parts, products, repository } from './products';
import { actions, bar, changelog, Footer, HeaderLogo, list, ThemeButton } from './site';
import { phase4 } from './status';

/** The frame of the home page and of the product pages. */
export function SiteLayout({ title, children }: { title: string; children: ReactNode }) {
  useEffect(() => {
    document.title = title;
  }, [title]);
  return (
    <HomeLayout
      nav={{ title: <HeaderLogo />, url: '/', transparentMode: 'top' }}
      links={[...bar, ...list, changelog, ...actions]}
      slots={{ themeSwitch: ThemeButton }}
    >
      {children}
      <Footer />
    </HomeLayout>
  );
}

export function Section({
  id,
  title,
  text,
  chip,
  children,
}: {
  id?: string;
  title: string;
  /** The state of what the section shows, if it does not work yet. */
  chip?: string;
  text: ReactNode;
  children: ReactNode;
}) {
  return (
    <section id={id} className="au-section">
      <header>
        {chip && <span className="au-chip">{chip}</span>}
        <h2>{title}</h2>
        <p>{text}</p>
      </header>
      {children}
    </section>
  );
}

/** The address is the one in scripts/install.sh. */
const latest =
  'curl -fsSL https://github.com/knoxpo/auris-micro-os/releases/latest/download/install.sh | sh';

export function useCopy(text: string) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    await navigator.clipboard.writeText(text);
    setCopied(true);
    setTimeout(() => setCopied(false), 1600);
  };
  return [copied, copy] as const;
}

/** A line for the terminal. One that does not work yet is shown, but cannot be copied. */
export function Command({
  command = latest,
  prompt = '$',
  soon = false,
}: {
  command?: string;
  prompt?: string;
  soon?: boolean;
}) {
  const [copied, copy] = useCopy(command);
  if (soon)
    return (
      <p className="au-command">
        <span aria-hidden="true">{prompt}</span>
        <code>{command}</code>
      </p>
    );
  return (
    <button type="button" className="au-command" onClick={copy} aria-label={`Copy: ${command}`}>
      <span aria-hidden="true">{prompt}</span>
      <code>{command}</code>
      {copied ? <Check /> : <Copy />}
    </button>
  );
}

/** Paths of a circuit board that lead to the piece beside the text. Decoration only. */
export function Traces() {
  const paths = [
    'M0 84H250l46 46H620l40 40H1280',
    'M0 116H236l46 46H590l40 40H1280',
    'M0 420H330l54-54H640l36-36H1280',
    'M0 452H344l54-54H660l36-36H1280',
    'M0 484H358l54-54H680l36-36H1280',
    'M770 0V64l52 52V600',
    'M802 0V52l52 52V600',
    'M1090 0V90l-44 44V600',
  ];
  const pads = [[250, 84], [236, 116], [330, 420], [344, 452], [358, 484], [770, 64], [802, 52], [1090, 90]];
  return (
    <svg className="au-traces" viewBox="0 0 1280 600" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
      {paths.map((path) => (
        <path key={path} d={path} />
      ))}
      {pads.map(([x, y]) => (
        <circle key={`${x} ${y}`} cx={x} cy={y} r="4.5" />
      ))}
    </svg>
  );
}

/** A whole product page. Its `hero` is the one piece that shows the idea of the product. */
export function ProductPage({
  name,
  headline,
  lead,
  chip,
  start,
  hero,
  wide = false,
  closing,
  children,
}: {
  name: ProductName;
  headline: string;
  lead: ReactNode;
  chip?: string;
  /** The first docs page to read. */
  start: [label: string, url: string];
  hero: ReactNode;
  /** The hero piece takes the whole width, below the text. */
  wide?: boolean;
  closing: { title: string; text: string };
  children: ReactNode;
}) {
  const product = products.find((entry) => entry.name === name) ?? products[0];
  // Micro OS and its parts lead to each other, and so do the products beside it.
  const family = 'part' in product || product === products[0] ? [products[0], ...parts] : domains;
  return (
    <SiteLayout title={product.title}>
      <section className="au-product" data-wide={wide || undefined}>
        <Traces />
        <div className="au-wide">
          <div className="au-product-text">
            <p className="au-product-name">
              <span className="size-11 flex-none">
                <ModuleMark name={name} />
              </span>
              <span>
                {'part' in product && <Link to={products[0].url}>Micro OS</Link>}
                {'part' in product ? name.replace(/^Auris /, '') : name}
              </span>
              {chip && <span className="au-chip">{chip}</span>}
            </p>
            <h1>{headline}</h1>
            <p>{lead}</p>
            <div className="flex flex-wrap gap-3">
              <Link to={start[1]} className="au-button" data-primary>
                {start[0]}
              </Link>
              {start[1] !== product.docs && (
                <Link to={product.docs} className="au-button">
                  Read the docs
                </Link>
              )}
            </div>
          </div>
          <div className="min-w-0">{hero}</div>
        </div>
      </section>
      <div className="au-wide au-sections">
        {children}
        <section className="au-closing">
          <h2>{closing.title}</h2>
          <p>{closing.text}</p>
          <div className="mt-2 flex flex-wrap justify-center gap-3">
            <Link to={start[1]} className="au-button" data-primary>
              {start[0]}
            </Link>
            <a href={repository} className="au-button">
              View on GitHub
            </a>
          </div>
        </section>
        <nav className="au-others" aria-label="The other parts of Auris">
          {family
            .filter((entry) => entry !== product)
            .map((entry) => (
              <Link key={entry.url} to={entry.url}>
                <span className="size-10 flex-none">
                  <ModuleMark name={entry.name} />
                </span>
                <span>
                  <strong>{entry.name}</strong>
                  {entry.short}
                </span>
                <ArrowRight />
              </Link>
            ))}
        </nav>
      </div>
    </SiteLayout>
  );
}

/** What the product does, each with the page that explains it. */
export function Points({
  points,
}: {
  points: Array<{ title: ReactNode; text: string; url: string }>;
}) {
  return (
    <ul className="au-points">
      {points.map(({ title, text, url }) => (
        <li key={url}>
          <Link to={url}>
            <h3>{title}</h3>
            <p>{text}</p>
            <span className="au-more">
              Read more <ArrowRight />
            </span>
          </Link>
        </li>
      ))}
    </ul>
  );
}

export type State = 'Works' | 'Partly' | 'Planned';

/** The way of something from today on, in the order of the roadmap. */
export function Steps({ steps }: { steps: Array<{ state: State; title: string; text: string }> }) {
  return (
    <ol className="au-steps">
      {steps.map(({ state, title, text }) => (
        <li key={title} data-state={state}>
          <span className="au-chip" data-on={state === 'Works' || undefined}>
            {state === 'Partly' ? 'In progress' : state}
          </span>
          <h3>{title}</h3>
          <p>{text}</p>
        </li>
      ))}
    </ol>
  );
}

/** What works and what does not, side by side and in plain words. */
export function Today({ works, tested = [], planned }: { works: string[]; tested?: string[]; planned: string[] }) {
  // Once phase 4 is in `main`, what was tested simply works.
  const done = phase4 === 'Works';
  const states = [
    { title: 'Works today', items: done ? [...works, ...tested] : works, Icon: Check, state: 'Works' },
    { title: 'Tested, comes next', items: done ? [] : tested, Icon: Check, state: 'Tested' },
    { title: 'Not yet', items: planned, Icon: Circle, state: 'Planned' },
  ].filter(({ items }) => items.length > 0);
  return (
    <Section
      title="Where it stands"
      text={
        <>
          An item counts as working only when a test has shown it.{' '}
          <Link to="/docs/status">Project status</Link>
        </>
      }
    >
      <div className="au-panels" data-count={states.length}>
        {states.map(({ title, items, Icon, state }) => (
          <div key={title} className="au-state" data-on={state === 'Works' || undefined} data-state={state}>
            <h3>{title}</h3>
            <ul>
              {items.map((item) => (
                <li key={item}>
                  <Icon aria-hidden="true" />
                  {item}
                </li>
              ))}
            </ul>
          </div>
        ))}
      </div>
    </Section>
  );
}
