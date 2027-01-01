import { type RefObject, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { Layout } from './circuit';
import { arrive, begin, release, waiting } from './intro';
import { HALF, markAt, MIDDLE } from './intro-mark';
import type { Outlets } from '@/lib/lanes';
import type { Scene } from './processor';

const watchTheme = (changed: () => void) => {
  const observer = new MutationObserver(changed);
  observer.observe(document.documentElement, { attributeFilter: ['class'] });
  return () => observer.disconnect();
};
const useDark = () =>
  useSyncExternalStore(watchTheme, () => document.documentElement.classList.contains('dark'));

/** The glyph of the opening, at one moment. */
function drawMark(
  shell: SVGGElement | null,
  core: SVGPathElement | null,
  time: number,
  [x, y]: [x: number, y: number],
  half: number,
) {
  if (!shell || !core) return;
  const mark = markAt(time);
  for (const part of [shell, core]) part.style.display = mark ? 'inline' : '';
  if (!mark) return;
  const scale = half / HALF;
  const place = `translate(${x - MIDDLE[0] * scale} ${y - MIDDLE[1] * scale}) scale(${scale})`;
  for (const part of [shell, core]) part.setAttribute('transform', place);
  const [solid, ...lines] = shell.children as unknown as SVGPathElement[];
  solid.setAttribute('d', `${mark.outer} ${mark.hole}`);
  solid.style.opacity = String(mark.shell);
  for (const [i, line] of lines.entries()) {
    line.setAttribute('d', i ? mark.hole : mark.outer);
    line.style.strokeDashoffset = String(1 - mark.drawn);
    line.style.opacity = String(mark.line);
  }
  core.setAttribute('d', mark.core);
  core.style.opacity = String(mark.eye);
}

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
  const shell = useRef<SVGGElement>(null);
  const core = useRef<SVGPathElement>(null);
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
          mark: (time, middle, half) => drawMark(shell.current, core.current, time, middle, half),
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
      {/* The rim is drawn over the shell, and the silicon wakes behind the core. */}
      <svg className="au-intro-mark" aria-hidden="true">
        <g ref={shell}>
          <path fillRule="evenodd" />
          <path className="line" pathLength={1} />
          <path className="line" pathLength={1} />
        </g>
      </svg>
      <canvas
        ref={canvas}
        role="img"
        aria-label="A processor on its board. Signals run along the paths between its parts and to the flash beside it."
      />
      <svg className="au-intro-mark" aria-hidden="true">
        <path ref={core} />
      </svg>
    </div>
  );
}
