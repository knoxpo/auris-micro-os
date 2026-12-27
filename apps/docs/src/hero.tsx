import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { Link } from 'react-router';
import type { Outlets } from './lanes';
import type { Scene } from './processor';
import { Meaning } from './site';

const watchTheme = (changed: () => void) => {
  const observer = new MutationObserver(changed);
  observer.observe(document.documentElement, { attributeFilter: ['class'] });
  return () => observer.disconnect();
};
const useDark = () =>
  useSyncExternalStore(watchTheme, () => document.documentElement.classList.contains('dark'));

/** The first section. `outlets` learns where the lanes leave the circuit. */
export function Hero({ outlets }: { outlets: Outlets }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const gap = useRef<HTMLDivElement>(null);
  const [scene, setScene] = useState<Scene | null>(null);
  const [failed, setFailed] = useState(false);
  const dark = useDark();

  useEffect(() => {
    let gone = false;
    let made: Scene | undefined;
    // Its own chunk, so the text of the page does not wait for it.
    import('./processor')
      .then(({ createProcessor }) => {
        if (gone || !canvas.current || !gap.current) return;
        const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
        made = createProcessor(canvas.current, gap.current, still, outlets);
        setScene(made);
      })
      .catch(() => setFailed(true));
    return () => {
      gone = true;
      made?.dispose();
    };
  }, [outlets]);
  useEffect(() => scene?.colour('#7475d6', dark), [scene, dark]);

  return (
    <section className="au-hero">
      <div
        className="au-scene"
        data-ready={scene ? true : undefined}
        data-failed={failed || undefined}
      >
        <canvas
          ref={canvas}
          role="img"
          aria-label="A processor on its board. Signals run along the paths between its parts and to the flash beside it."
        />
      </div>
      <div className="au-hero-text">
        <h1>
          Build closer
          <br />
          to hardware.
        </h1>
        <Meaning />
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
