import { Blocks, Cable, Droplets, Gauge, Library, Lightbulb, type LucideIcon } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { Link } from 'react-router';
import { draw, type Outlets, type Point } from '../lanes';
import { ModuleMark } from '../marks';
import { SiteLayout } from '../product';
import { products } from '../products';
import { ProcessorScene } from '../processor-scene';

const { name, title } = products.find(({ url }) => url === '/marketplace') ?? products[0];

const packages: Array<[LucideIcon, string]> = [
  [Cable, 'Drivers'],
  [Library, 'Libraries'],
  [Blocks, 'App parts'],
];
const devices: Array<[LucideIcon, string]> = [
  [Lightbulb, 'Your lamp'],
  [Droplets, 'Your pump'],
  [Gauge, 'Your sensor'],
];

/** From the edge of a card, at the height of a row, to a pin. `beyond` is a point on the way out of that pin. */
function laneTo([edge, row]: Point, pin: Point, beyond: Point): Point[] {
  const slope = (beyond[0] - pin[0]) / (beyond[1] - pin[1]);
  // A row that is not below its pin gets a short way out, and then a turn.
  const y = Math.max(row, pin[1] + 12);
  const turn: Point = [pin[0] + (y - pin[1]) * slope, y];
  return y === row ? [[edge, row], turn, pin] : [[edge, row], [turn[0], row], turn, pin];
}

/** Lanes from the packages into the processor, and from there to the devices. */
function Lanes({ outlets }: { outlets: Outlets }) {
  const svg = useRef<SVGSVGElement>(null);
  useEffect(() => {
    const element = svg.current;
    const section = element?.parentElement;
    if (!element || !section) return;
    let rows: Point[] = [];
    let left = 0;
    const show = () => {
      const lanes = [...element.children];
      const { now } = outlets;
      for (const [i, lane] of lanes.entries()) {
        const outlet = now[i];
        const place = ([x, y]: Point): Point => [x + left, y];
        // Without a circuit, the lanes go straight across.
        const points = outlet
          ? laneTo(rows[i], place(outlet[0]), place(outlet[1]))
          : [rows[i], [section.clientWidth / 2, rows[i][1]] as Point];
        const path = draw(i < 3 ? points : points.toReversed(), 14);
        for (const each of lane.children) each.setAttribute('d', path);
      }
    };
    const measure = () => {
      const origin = section.getBoundingClientRect();
      left = (section.querySelector('.au-scene')?.getBoundingClientRect().left ?? origin.left) - origin.left;
      rows = [...section.querySelectorAll('.au-market-card li')].map((row, i) => {
        const card = row.closest('.au-market-card') as Element;
        const { top, height } = row.getBoundingClientRect();
        const { left, right } = card.getBoundingClientRect();
        return [(i < 3 ? right : left) - origin.left, top + height / 2 - origin.top];
      });
      show();
    };
    const observer = new ResizeObserver(measure);
    observer.observe(section);
    outlets.changed = show;
    measure();
    return () => {
      observer.disconnect();
      outlets.changed = undefined;
    };
  }, [outlets]);
  return (
    <svg ref={svg} className="au-market-lanes" aria-hidden="true">
      {[...packages, ...devices].map(([, label], i) => (
        <g key={label}>
          <path />
          <path className="light" pathLength="100" style={{ animationDelay: `${(i % 3) * -1.3 - (i > 2 ? 2 : 0)}s` }} />
        </g>
      ))}
    </svg>
  );
}

function Card({ title, items }: { title: string; items: typeof packages }) {
  return (
    <div className="au-market-card">
      <h2>{title}</h2>
      <ul>
        {items.map(([Icon, label]) => (
          <li key={label}>
            <Icon aria-hidden="true" />
            {label}
          </li>
        ))}
      </ul>
    </div>
  );
}

/** One window: packages on one side, devices on the other, and the processor between them. */
export default function Marketplace() {
  const gap = useRef<HTMLDivElement>(null);
  const [outlets] = useState<Outlets>(() => ({ rest: null, now: [] }));
  return (
    <SiteLayout title={title}>
      <section className="au-market">
        <ProcessorScene gap={gap} outlets={outlets} layout="sides" />
        <Lanes outlets={outlets} />
        <header>
          <p className="au-product-name">
            <span className="size-9 flex-none">
              <ModuleMark name={name} />
            </span>
            {name}
          </p>
          <h1>Coming soon.</h1>
        </header>
        <div className="au-market-way">
          <Card title="Marketplace" items={packages} />
          <div ref={gap} className="au-market-gap" />
          <Card title="Your devices" items={devices} />
        </div>
        <footer>
          <p>One place to find what others have built for Auris, and to bring it to your devices.</p>
          <div>
            <Link to="/packages" className="au-button" data-primary>
              How packages are planned
            </Link>
            <Link to="/drivers" className="au-button">
              See the drivers
            </Link>
          </div>
        </footer>
      </section>
    </SiteLayout>
  );
}
