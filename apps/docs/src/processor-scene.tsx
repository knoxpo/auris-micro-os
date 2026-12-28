import { type RefObject, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { Layout } from './circuit';
import { arrive, begin, release, waiting } from './intro';
import type { Outlets } from './lanes';
import type { Scene } from './processor';

const watchTheme = (changed: () => void) => {
  const observer = new MutationObserver(changed);
  observer.observe(document.documentElement, { attributeFilter: ['class'] });
  return () => observer.disconnect();
};
const useDark = () =>
  useSyncExternalStore(watchTheme, () => document.documentElement.classList.contains('dark'));

/**
 * The processor, behind the content of a section. It goes where `gap` is, if that has a height.
 * `outlets` learns where the lanes leave the circuit.
 */
export function ProcessorScene({
  gap,
  outlets,
  layout = 'down',
}: {
  gap: RefObject<HTMLDivElement | null>;
  outlets: Outlets;
  layout?: Layout;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [scene, setScene] = useState<Scene | null>(null);
  const [ready, setReady] = useState(false);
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
        made = createProcessor(canvas.current, gap.current, still, outlets, layout, waiting() ? {
          begin: () => begin(() => made?.hurry()),
          arrive,
          release,
        } : undefined);
        setScene(made);
        return made.ready.then(() => !gone && setReady(true));
      })
      .catch(() => {
        setFailed(true);
        arrive();
      });
    return () => {
      gone = true;
      made?.dispose();
    };
  }, [gap, outlets, layout]);
  useEffect(() => scene?.colour('#7475d6', dark), [scene, dark]);

  return (
    <div
      className="au-scene"
      data-ready={ready || undefined}
      data-failed={failed || undefined}
    >
      <canvas
        ref={canvas}
        role="img"
        aria-label="A processor on its board. Signals run along the paths between its parts and to the flash beside it."
      />
    </div>
  );
}
