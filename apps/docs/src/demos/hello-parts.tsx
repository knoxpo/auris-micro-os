import { type ReactNode, useContext, useState } from 'react';
import { Link } from 'react-router';
import { Snippets } from '@/components/code';

/** Each part of hello: its lines in `program` of `emulator.ts`, counted from 0, and a picture. */
const parts: { name: string; lines: number[]; what: string; here: string; url: string; picture: ReactNode }[] = [
  {
    name: 'Duration',
    lines: [7],
    what: 'A length of time, such as one second. Not a time of day.',
    here: 'Here it is the gap between two lines.',
    url: '/docs/kernel/reference/time#duration',
    picture: (
      <>
        <path d="M20 70H220M50 60V80M190 60V80" />
        <path className="on" d="M50 40H190M58 34 50 40 58 46M182 34 190 40 182 46" />
        <text x="120" y="28">1,000 ms</text>
        <text x="50" y="98">now</text>
        <text x="190" y="98">next</text>
      </>
    ),
  },
  {
    name: 'priority',
    lines: [2],
    what: 'How urgent a thread is, from 1 to 31. The highest one that has work runs.',
    here: 'Here it is 5. Any number would do, because main is the only thread here.',
    url: '/docs/kernel/reference/threads#priority',
    picture: (
      <>
        <path d="M60 14V104M60 14H72M60 88H72M60 104H72" />
        <path className="on" d="M60 88H92" />
        <circle className="fill" cx="98" cy="88" r="5" />
        <text className="start" x="80" y="18">31, most urgent</text>
        <text className="start" x="112" y="92">5, main</text>
        <text className="start" x="80" y="112">0, only when idle</text>
      </>
    ),
  },
  {
    name: 'stack',
    lines: [2],
    what: 'The memory in which a thread keeps its variables and where to go back to.',
    here: 'Here it is 4,096 bytes, and no other thread may use it.',
    url: '/docs/kernel/reference/threads#stack',
    picture: (
      <>
        <rect x="50" y="10" width="70" height="98" rx="5" />
        <rect className="fill" x="54" y="14" width="62" height="20" rx="2" />
        <rect className="fill" x="54" y="37" width="62" height="14" rx="2" />
        <path d="M85 60V88M79 81 85 88 91 81" />
        <text className="start" x="132" y="36">in use</text>
        <text className="start" x="132" y="84">still free</text>
      </>
    ),
  },
  {
    name: 'auris::main',
    lines: [2, 3],
    what: 'It makes the function below it the first thread: a job that runs beside others.',
    here: 'Here the thread gets its name, main, from the function.',
    url: '/docs/sdk/reference/decorators#aurismain',
    picture: (
      <>
        <rect className="on" x="88" y="42" width="64" height="30" rx="5" />
        <text x="120" y="61">thread</text>
        <path d="M88 50 66 30M152 50 174 30M88 64 66 86M152 64 174 86" />
        <text x="44" y="26">"main"</text>
        <text x="196" y="26">priority 5</text>
        <text x="44" y="102">4,096 bytes</text>
        <text x="196" y="102">fn main</text>
      </>
    ),
  },
  {
    name: 'ThreadCx',
    lines: [3, 4, 8],
    what: 'A pass that says: this code runs in a thread, so it may wait.',
    here: 'Here main shows its pass to read the clock and to sleep.',
    url: '/docs/kernel/reference/context#threadcx',
    picture: (
      <>
        <rect className="on" x="18" y="34" width="70" height="46" rx="6" />
        <text x="53" y="62">cx</text>
        <path d="M88 57H112M112 25V89M112 25H128M112 57H128M112 89H128" />
        <text className="start" x="136" y="29">now</text>
        <text className="start" x="136" y="61">sleep_until</text>
        <text className="start" x="136" y="93">wait for others</text>
      </>
    ),
  },
];

export default function HelloParts() {
  const [name, setName] = useState('Duration');
  const lines = (useContext(Snippets).program ?? '').split('\n');
  const part = parts.find((other) => other.name === name) ?? parts[0];
  return (
    <div className="au-hello">
      <div className="au-parts">
        {parts.map((other) => (
          <button
            key={other.name}
            type="button"
            className="au-part"
            aria-expanded={other === part}
            onClick={() => setName(other.name)}
          >
            {other.name}
          </button>
        ))}
      </div>
      <pre className="shiki">
        <code>
          {lines.map((line, index) => (
            <span
              // The program never changes.
              key={index}
              className="au-hello-line"
              data-on={part.lines.includes(index) || undefined}
              dangerouslySetInnerHTML={{ __html: line || ' ' }}
            />
          ))}
        </code>
      </pre>
      <div className="au-panel" data-tone="accent" role="status">
        <svg className="au-hello-picture" viewBox="0 0 240 118" aria-hidden="true">
          {part.picture}
        </svg>
        <p>
          <strong>{part.name}.</strong> {part.what} {part.here}{' '}
          <Link to={part.url}>All about {part.name}</Link>
        </p>
      </div>
    </div>
  );
}
