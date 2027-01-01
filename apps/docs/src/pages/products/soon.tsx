import { type ReactNode, useEffect, useRef, useState } from 'react';
import { Link } from 'react-router';
import { draw, type Outlets, type Point } from '@/lib/lanes';
import { ModuleMark } from '@/components/marks';
import { SiteLayout } from '@/components/product';
import { type ProductName, products } from '@/data/products';
import { ProcessorScene } from '@/components/processor/processor-scene';

/** From the edge of a card, at the height of a row, to a pin. `beyond` is a point on the way out of that pin. */
function laneTo([edge, row]: Point, pin: Point, beyond: Point): Point[] {
  const slope = (beyond[0] - pin[0]) / (beyond[1] - pin[1]);
  // A row that is not below its pin gets a short way out, and then a turn.
  const y = Math.max(row, pin[1] + 12);
  const turn: Point = [pin[0] + (y - pin[1]) * slope, y];
  return y === row ? [[edge, row], turn, pin] : [[edge, row], [turn[0], row], turn, pin];
}

/** Lanes from the left into the processor, and from there to the right: between cards, or across the window. */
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
      if (rows.length === 0) {
        const { top, height } = (section.querySelector('.au-market-gap') as Element).getBoundingClientRect();
        rows = [0, 1, 2, 3, 4, 5].map((i) => [
          i < 3 ? 0 : section.clientWidth,
          top - origin.top + height * (0.61 + 0.15 * (i % 3)),
        ]);
      }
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
      {[0, 1, 2, 3, 4, 5].map((i) => (
        <g key={i}>
          <path />
          <path className="light" pathLength="100" style={{ animationDelay: `${(i % 3) * -1.3 - (i > 2 ? 2 : 0)}s` }} />
        </g>
      ))}
    </svg>
  );
}

/** One window for a product that is not there yet: the processor, what it will be, and where to go meanwhile. */
export function Soon({
  name,
  text,
  links,
  before,
  after,
}: {
  name: ProductName;
  text: string;
  links: Array<[label: string, url: string]>;
  /** What stands on either side of the processor. */
  before?: ReactNode;
  after?: ReactNode;
}) {
  const gap = useRef<HTMLDivElement>(null);
  const [outlets] = useState<Outlets>(() => ({ rest: null, now: [] }));
  const { title } = products.find((product) => product.name === name) ?? products[0];
  return (
    <SiteLayout title={title}>
      <section className="au-market" data-open={!before || undefined}>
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
          {before}
          <div ref={gap} className="au-market-gap" />
          {after}
        </div>
        <footer>
          <p>{text}</p>
          <div>
            {links.map(([label, url], i) => (
              <Link key={url} to={url} className="au-button" data-primary={i === 0 || undefined}>
                {label}
              </Link>
            ))}
          </div>
        </footer>
      </section>
    </SiteLayout>
  );
}
