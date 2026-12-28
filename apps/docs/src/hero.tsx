import { useRef } from 'react';
import { Link } from 'react-router';
import type { Outlets } from './lanes';
import { ProcessorScene } from './processor-scene';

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
          Auris Micro OS is a small real-time operating system in Rust, with a kernel and a
          bootloader of its own.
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
