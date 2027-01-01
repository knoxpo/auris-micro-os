import { Pause, Play } from 'lucide-react';
import { type CSSProperties, useContext, useEffect, useMemo, useRef, useState } from 'react';
import { Snippets } from '@/components/code';
import { type Moment, moments, steps } from './scene';

const states = {
  empty: 'No program yet',
  resets: 'Restarting',
  runs: 'Running',
};

/** The board with what is connected to it. A button closes its line, and the lamp follows. */
function Bench({ board, wired, pressed }: Pick<Moment, 'board' | 'wired' | 'pressed'>) {
  const pins = [0, 1, 2, 3, 4, 5].map((i) => 88 + i * 13);
  return (
    <svg
      viewBox="0 0 240 132"
      className="au-bench"
      data-wired={wired || undefined}
      data-pressed={pressed || undefined}
      data-board={board}
    >
      <path d="M43 66H80" className="line" />
      <path d="M160 66H199" className="line" />
      {pins.map((x) => (
        <g key={x} className="pins">
          <rect x={x - 3.5} y="21" width="7" height="8" />
          <rect x={x - 3.5} y="103" width="7" height="8" />
        </g>
      ))}
      <rect x="80" y="28" width="80" height="76" rx="9" className="chip" />
      <rect x="108" y="54" width="24" height="24" rx="6" className="core" />
      <g className="part">
        <rect x="13" y="51" width="30" height="30" rx="7" className="case" />
        <circle cx="28" cy="66" r="8" className="cap" />
        <text x="28" y="100">start</text>
      </g>
      <g className="part">
        <circle cx="212" cy="66" r="24" className="glow" />
        <circle cx="212" cy="66" r="13" className="lamp" />
        <text x="212" y="100">lamp</text>
      </g>
    </svg>
  );
}

/** An open file. Its lines are coloured with the pages, so only how much of them shows changes. */
function Editor({ file }: { file: NonNullable<Moment['file']> }) {
  const html = useContext(Snippets)[file.snippet] ?? '';
  const lines = useMemo(() => html.replace(/^<code[^>]*>|<\/code>$/g, '').split('\n'), [html]);
  return (
    <ol className="au-edit">
      {lines.slice(0, file.lines + (file.typed ? 1 : 0)).map((line, i) => (
        <li key={i} data-now={i === file.lines || undefined}>
          <span
            style={i === file.lines ? ({ '--typed': `${file.typed}ch` } as CSSProperties) : undefined}
            // biome-ignore lint/security/noDangerouslySetInnerHtml: made by scripts/highlight.ts.
            dangerouslySetInnerHTML={{ __html: line }}
          />
        </li>
      ))}
    </ol>
  );
}

/** From no project to a running device, played from start to end, again and again. */
export function CliScene() {
  const [at, setAt] = useState(0);
  const [playing, setPlaying] = useState(true);
  const [seen, setSeen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const screen = useRef<HTMLDivElement>(null);
  const now = moments[at];

  // It waits where it is while nobody can see it.
  useEffect(() => {
    if (!root.current) return;
    const observer = new IntersectionObserver(([entry]) => setSeen(entry.isIntersecting), { threshold: 0.2 });
    observer.observe(root.current);
    return () => observer.disconnect();
  }, []);
  // Without motion, the end of the scene stands still, and the reader can start it.
  useEffect(() => {
    if (!matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    setPlaying(false);
    setAt(moments.length - 1);
  }, []);
  useEffect(() => {
    if (!playing || !seen) return;
    const timer = setTimeout(() => setAt((at + 1) % moments.length), now.wait);
    return () => clearTimeout(timer);
  }, [at, now, playing, seen]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: follows what is written.
  useEffect(() => {
    if (screen.current) screen.current.scrollTop = screen.current.scrollHeight;
  }, [at]);

  const { file, ask, prompt } = now;
  const width = Math.max(0, ...(ask?.items ?? []).map(({ name }) => name.length));
  return (
    <div ref={root} className="au-emulator au-play">
      <p className="sr-only">
        A scene that plays by itself: {steps.map(({ title, text }) => `${title}. ${text}`).join(' ')}
      </p>
      <div className="au-terminal">
        <div className="au-terminal-bar">
          <span aria-hidden="true">{file ? file.name : 'auris'}</span>
          <span>
            Emulation
            <button
              type="button"
              onClick={() => setPlaying(!playing)}
              aria-label={playing ? 'Pause the scene' : 'Play the scene'}
            >
              {playing ? <Pause /> : <Play />}
            </button>
          </span>
        </div>
        <div ref={screen} className="au-screen" aria-hidden="true">
          {file ? (
            <Editor file={file} />
          ) : (
            <>
              {now.lines.map((line, i) => (
                <pre key={i} data-kind={line.kind}>
                  {line.text}
                </pre>
              ))}
              {ask && (
                <div className="au-ask">
                  <p>{ask.title}</p>
                  {ask.items.map(({ name, about }, i) => (
                    <div key={name} className="au-play-item" data-chosen={i === ask.chosen || undefined}>
                      <span>{i === ask.chosen ? '●' : '○'}</span>
                      <span style={{ minWidth: `${width}ch` }}>{name}</span>
                      <span>{about}</span>
                    </div>
                  ))}
                </div>
              )}
              {prompt && (
                <pre data-kind="command">
                  {prompt.place} $ {prompt.typed}
                  <span className="au-play-cursor" />
                </pre>
              )}
            </>
          )}
        </div>
        <ol className="au-play-steps" aria-hidden="true">
          {steps.map(({ name }, i) => (
            <li key={name} data-state={i < now.step ? 'done' : i === now.step ? 'now' : undefined}>
              {name}
            </li>
          ))}
        </ol>
      </div>
      <div className="au-virtual" aria-hidden="true">
        <Bench board={now.board} wired={now.wired} pressed={now.pressed} />
        <p className="au-play-state" data-board={now.board}>
          {states[now.board]}
        </p>
        <div className="au-play-text">
          <p className="au-virtual-state">{steps[now.step].title}</p>
          <p>{steps[now.step].text}</p>
        </div>
      </div>
    </div>
  );
}
