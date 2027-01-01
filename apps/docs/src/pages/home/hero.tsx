import { useRef } from 'react';
import { Link } from 'react-router';
import type { Outlets } from '@/lib/lanes';
import { ProcessorScene } from '@/components/processor/processor-scene';

/** The first section. `outlets` learns where the lanes leave the circuit. */
export function Hero({ outlets }: { outlets: Outlets }) {
  const gap = useRef<HTMLDivElement>(null);
  return (
    <section className="au-hero">
      <ProcessorScene gap={gap} outlets={outlets} />
      <div className="au-hero-text">
        <h1>
          Build closer
          <br />
          to hardware.
        </h1>
        <p>
          Auris is the small operating system below your product. It reacts in time, comes back
          from a bad update, and tells you why something failed.
        </p>
        <div className="flex flex-wrap gap-3">
          <Link to="/docs/quick-start" className="au-button" data-primary>
            Get started
          </Link>
          <Link to="/docs" className="au-button">
            Read the docs
          </Link>
        </div>
      </div>
      <div ref={gap} className="au-gap" />
    </section>
  );
}
