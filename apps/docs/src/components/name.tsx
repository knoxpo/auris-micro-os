import type { ReactNode } from 'react';
import { Link } from 'react-router';
import { aboutPage } from '@/data/products';
import { Section } from './product';

/** What the letters of the name stand for, from the brand guide. */
export function Meaning() {
  return (
    <span className="au-meaning">
      {['Adaptive', 'Unified', 'Runtime', 'for', 'Integrated', 'Systems'].map((word) =>
        word === 'for' ? (
          'for '
        ) : (
          <span key={word}>
            <b>{word[0]}</b>
            {word.slice(1)}{' '}
          </span>
        ),
      )}
    </span>
  );
}

/** One program, and the boards it can move to. Only the first one is there today. */
function Adaptive() {
  return (
    <>
      <rect x="70" y="12" width="100" height="34" rx="7" className="box lit" />
      <text x="120" y="33">program</text>
      <path d="M120 46V66L112 74H48L40 82V94" className="wire" pathLength="1" data-lit />
      <path d="M120 46V94" className="wire" strokeDasharray="4 5" />
      <path d="M120 46V66L128 74H192L200 82V94" className="wire" strokeDasharray="4 5" />
      {[40, 120, 200].map((x, i) => (
        <g key={x}>
          {[-14, 0, 14].map((shift) => (
            <path key={shift} d={`M${x + shift} 94v-5M${x + shift} 134v5`} className="pin" />
          ))}
          <rect x={x - 24} y="94" width="48" height="40" rx="6" className="box" data-lit={i === 0 || undefined} strokeDasharray={i ? '4 5' : undefined} />
          <rect x={x - 8} y="106" width="16" height="16" rx="3" className="core" data-lit={i === 0 || undefined} />
        </g>
      ))}
    </>
  );
}

/** Four parts around one core. */
function Unified() {
  const parts: Array<[name: string, x: number, y: number]> = [
    ['kernel', 22, 14],
    ['boot', 124, 14],
    ['SDK', 22, 80],
    ['CLI', 124, 80],
  ];
  return (
    <>
      {parts.map(([name, x, y]) => (
        <g key={name}>
          <rect x={x} y={y} width="94" height="58" rx="8" className="box" data-lit />
          <text x={x + (x < 100 ? 40 : 54)} y={y + 33}>{name}</text>
        </g>
      ))}
      <rect x="102" y="58" width="36" height="36" rx="9" className="gap" />
      <rect x="108" y="64" width="24" height="24" rx="6" className="core" data-lit />
    </>
  );
}

/** Your code above, and below it the runtime, which gives the processor to one thread at a time. */
function Runtime() {
  const runs: Array<[row: number, from: number, to: number]> = [
    [2, 0, 34],
    [1, 34, 74],
    [0, 74, 106],
    [1, 106, 132],
    [2, 132, 188],
  ];
  return (
    <>
      {[0, 1, 2].map((row) => (
        <path key={row} d={`M26 ${26 + row * 27}H214`} className="wire" />
      ))}
      {runs.map(([row, from, to]) => (
        <g key={from}>
          <path d={`M${27 + from} ${26 + row * 27}V112`} className="wire" strokeDasharray="2 4" />
          <rect x={26 + from} y={17 + row * 27} width={to - from - 2} height="18" rx="4" className="core" data-row={row} data-lit />
        </g>
      ))}
      <rect x="26" y="108" width="188" height="30" rx="7" className="box lit" />
      <text x="120" y="127">runtime</text>
    </>
  );
}

/** Things with a small computer inside: a pump, a door bell and a sensor. */
function Integrated() {
  const core = (x: number, y: number) => (
    <>
      <path d={`M${x - 5} ${y - 10}v-4M${x + 5} ${y - 10}v-4M${x - 5} ${y + 10}v4M${x + 5} ${y + 10}v4`} className="pin" />
      <rect x={x - 10} y={y - 10} width="20" height="20" rx="5" className="core" data-lit />
    </>
  );
  return (
    <>
      <path d="M12 68h10M70 68h10" className="wire" />
      <circle cx="46" cy="68" r="26" className="box" />
      <path d="M28 94v14h36V94" className="wire" />
      {core(46, 68)}
      <rect x="98" y="28" width="44" height="80" rx="12" className="box" />
      <circle cx="120" cy="48" r="8" className="wire" />
      {core(120, 82)}
      <path d="M194 42V28M182 26a17 17 0 0 1 24 0M174 18a28 28 0 0 1 40 0" className="wire" />
      <rect x="170" y="42" width="48" height="50" rx="8" className="box" />
      <path d="M194 92v18" className="wire" />
      {core(194, 67)}
      {([['pump', 46], ['door bell', 120], ['sensor', 194]] as const).map(([name, x]) => (
        <text key={name} x={x} y="134" className="faint">{name}</text>
      ))}
    </>
  );
}

const words: Array<[letters: string, word: string, text: string, picture: ReactNode]> = [
  [
    'A',
    'Adaptive',
    'The kernel is not tied to one chip, so your program can move with you. The first board works, and more are planned.',
    <Adaptive key="a" />,
  ],
  [
    'U',
    'Unified',
    'The kernel, the bootloader, the SDK and the command are one system, made to work together.',
    <Unified key="u" />,
  ],
  [
    'R',
    'Runtime',
    'It runs below your code, decides which thread goes next, and wakes those that wait.',
    <Runtime key="r" />,
  ],
  [
    'IS',
    'Integrated Systems',
    'It is made for the small computers inside other things, where memory is short and nobody is there to press reset.',
    <Integrated key="i" />,
  ],
];

export const reasons = [
  [
    'Why it exists',
    'The code of a product is often small. The work below it is not: reacting in time, updating safely, and saying what went wrong. Every team builds that again.',
  ],
  [
    'Our vision',
    'Every small device can be relied on: it reacts in time, survives a bad update, and can tell why it failed.',
  ],
  [
    'Our mission',
    'Do the work below the product once, in the open, and test it hard. Then each team can give its time to the product itself.',
  ],
];

/** The words of the name, each with a picture. */
export function Words() {
  return (
    <ul className="au-name-words">
      {words.map(([letters, word, text, picture]) => (
        <li key={word}>
          <svg viewBox="0 0 240 150" aria-hidden="true">
            {picture}
          </svg>
          <h3>
            <span aria-hidden="true">{letters}</span>
            {word}
          </h3>
          <p>{text}</p>
        </li>
      ))}
    </ul>
  );
}

/** Why Auris has its name, and what it is for. */
export function Name() {
  return (
    <Section
      title="What Auris stands for"
      text={
        <>
          <Meaning />
          <Link to={aboutPage.url} className="mt-2 block w-fit">
            More about Auris
          </Link>
        </>
      }
    >
      <div className="au-name">
        <Words />
        <dl className="au-name-reasons">
          {reasons.map(([title, text]) => (
            <div key={title}>
              <dt>{title}</dt>
              <dd>{text}</dd>
            </div>
          ))}
        </dl>
      </div>
    </Section>
  );
}
