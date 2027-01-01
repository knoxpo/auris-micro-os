import { useId } from 'react';
import { drawing } from '@/components/logo';
import { journey } from '@/data/roadmap';

/*
 * The glyph of Auris on its way through the roadmap. It starts as a thin wire, fills layer by layer
 * to the exact mark, and then gets its gear. What belongs to a phase that is only planned is a
 * dashed drawing and never solid. brand/README.md allows this on the page /roadmap only.
 */

const at = (id: (typeof journey)[number]['id']) => journey.findIndex((phase) => phase.id === id);
const clamp = (x: number) => Math.min(1, Math.max(0, x));
const soft = (x: number) => x * x * (3 - 2 * x);

/** The phase that brings each piece. */
const gear = {
  heart: at('M1'),
  antenna: at('M2'),
  legs: at('M3'),
  shield: at('M4'),
  backpack: at('M4'),
  arms: at('M5'),
  belt: at('M5'),
  companions: at('Nano and Lite'),
  waves: at('M6'),
  rocket: at('M7'),
  apps: at('AR'),
  badge: at('M8'),
  core: at('MP'),
  links: at('AE'),
  antennas: at('M9'),
  fleet: at('M10'),
};
export type Gear = keyof typeof gear;
export const pieces = Object.keys(gear) as Gear[];
export const arrives = (piece: Gear) => gear[piece];

/** The body at each phase until it is the exact mark: how wide it is, and how full. */
const body = [
  [0.56, 0],
  [0.62, 0.2],
  [0.72, 0.45],
  [1, 1],
];

/** How far it has grown at a place in the journey. 0 is the first phase, 1.5 is between the second and third. */
export function growthAt(position: number) {
  const place = Math.min(Math.max(position, 0), journey.length - 1);
  const from = Math.min(Math.floor(place), body.length - 1);
  const to = Math.min(from + 1, body.length - 1);
  const by = soft(clamp(place - from));
  const [width, full] = body[from].map((value, i) => value + (body[to][i] - value) * by);
  const grown = Object.fromEntries(
    pieces.map((piece) => [piece, soft(clamp((place - gear[piece] + 0.7) / 0.7))]),
  ) as Record<Gear, number>;
  return { width, full, grown };
}

const LAYERS = 8;
const HEIGHT = 106;
const [outline] = drawing.shell.split(/(?<=Z)\s*/);

/** One arm, flexed. The other one is its mirror. */
function Arm() {
  return (
    <g className="arm">
      <path className="limb" d="M6 52L-27 64L-31 30" />
      <ellipse className="solid" cx="-14" cy="50" rx="13" ry="10.5" transform="rotate(-20 -14 50)" />
      <circle className="solid" cx="-31" cy="25" r="9.5" />
    </g>
  );
}

/** One of the smaller sizes beside Auris. */
function Companion({ name, place }: { name: 'nano' | 'lite'; place: string }) {
  return (
    <g className="watcher">
      <g className="buddy">
        <g transform={place}>
          <path className={name} fillRule="evenodd" d={drawing.shell} />
          <g className="eye">
            <path className={name} d={drawing.core} />
          </g>
        </g>
      </g>
    </g>
  );
}

/** `planned` is the first phase where nothing is done yet. Its gear and all after it is only drawn. */
export function GrowingMark({ position, planned }: { position: number; planned: number }) {
  const clip = useId();
  const { width, full, grown } = growthAt(position);
  /** A piece grows out of the point where it is fixed to the body. */
  const piece = (name: Gear, x: number, y: number) => ({
    'data-planned': gear[name] >= planned || undefined,
    opacity: clamp(grown[name] * 2),
    transform: `translate(${x} ${y}) scale(${Math.max(0.001, grown[name])}) translate(${-x} ${-y})`,
  });
  return (
    <svg className="au-growing" viewBox="-76 -74 252 262" aria-hidden="true">
      <g className="watcher">
        <g className="whole">
          <g {...piece('rocket', 50, 70)}>
            <path d="M-20 70q9 -16 18 0V106H-20Z M102 70q9 -16 18 0V106H102Z" />
            <path className="flame" d="M-17 110q6 20 6 22q0 -2 6 -22Z M105 110q6 20 6 22q0 -2 6 -22Z" />
          </g>
          <g {...piece('backpack', 50, 44)}>
            <rect className="pack" x="-13" y="16" width="126" height="60" rx="11" />
            <text x="-6.5" y="34">A</text>
            <text x="106.5" y="34">B</text>
          </g>
          <g {...piece('arms', 10, 52)}>
            <Arm />
          </g>
          <g transform="translate(100 0) scale(-1 1)">
            <g {...piece('arms', 10, 52)}>
              <Arm />
            </g>
          </g>
          <g {...piece('legs', 50, 100)}>
            <path className="limb leg" d="M31 102V124H24" />
            <path className="limb leg" d="M69 102V124H76" />
          </g>
          <g {...piece('antennas', 54, 4)}>
            <path d="M42 2L27 -24M66 2L81 -24" />
            <circle cx="25" cy="-28" r="4.5" />
            <circle cx="83" cy="-28" r="4.5" />
          </g>
          <g {...piece('waves', 54, -24)}>
            <path className="glass" d="M22 -34V-52a32 18 0 0 1 64 0V-34Z" />
            <path className="waves" d="M42 -38a18 18 0 0 1 24 0M34 -47a30 30 0 0 1 40 0M26 -56a42 42 0 0 1 56 0" />
            <rect x="132" y="-58" width="26" height="46" rx="5" />
            <path d="M141 -19H149M94 -42L126 -36" />
          </g>
          <g {...piece('apps', 0, 0)}>
            <path d="M-28 -32L2 4" />
            {[0, 1, 2, 3].map((i) => (
              <rect key={i} x={-74 + (i % 2) * 26} y={-72 + (i >> 1) * 26} width="14" height="14" rx="4" />
            ))}
          </g>
          <g {...piece('links', -54, -52)}>
            <path d="M-60 -65H-48M-60 -39H-48M-67 -58V-46M-41 -58V-46" />
          </g>
          <g {...piece('core', 131, 14)}>
            <path d={drawing.core} transform="translate(91.5 -65)" />
          </g>
          <g {...piece('antenna', 54, 4)}>
            <path className="glass" d="M42 4V-24a12 12 0 0 1 24 0V4Z" />
            <g className="aerial">
              <path className="limb thin" d="M54 4V-20" />
              <circle className="solid" cx="54" cy="-24" r="6" />
            </g>
          </g>

          {/* The body keeps its middle while it gets wider. */}
          <g transform={`translate(50 0) scale(${width} 1) translate(-50 0)`}>
            <clipPath id={clip}>
              {Array.from({ length: LAYERS }, (_, i) => {
                const step = HEIGHT / LAYERS;
                const there = clamp(full * LAYERS - i);
                // Thin gaps show the layers, until they close.
                const height = Math.max(0, there * step - 1.4 * (1 - full));
                return <rect key={i} x="-5" y={HEIGHT - i * step - height} width="110" height={height + (full === 1 ? 0.1 : 0)} />;
              })}
            </clipPath>
            {/* Glass has the colour of the page: the traces run up to the body, and not through it. */}
            <path className="glass" d={outline} />
            <path className="wire" d={drawing.shell} opacity={1 - full} />
            <path className="body" fillRule="evenodd" d={drawing.shell} clipPath={full === 1 ? undefined : `url(#${clip})`} />
            <g className="eye">
              <path className="core" d={drawing.core} opacity={0.45 + 0.55 * grown.heart} />
            </g>
          </g>

          <g {...piece('belt', 46, 95)}>
            {[0, 1, 2, 3].map((i) => (
              <rect key={i} className="cell" x={28 + i * 10} y="90.5" width="7.5" height="9" rx="2" />
            ))}
          </g>
          <g {...piece('shield', 92, 88)}>
            <g className="guard">
              <path className="shield" d="M92 68L109 74V88C109 99 101 106 92 110C83 106 75 99 75 88V74Z" />
              <path className="tick" d="M84.5 88.5L90 94L100 83" />
            </g>
          </g>
          <g {...piece('badge', 8, 96)}>
            <circle className="ground" cx="8" cy="98" r="16" />
            <text x="8" y="101.5">v0.1</text>
            <path className="rays" d="M-52 2L-62 -6M-58 18H-70M152 2L162 -6M158 18H170M-40 -14L-46 -26M140 92L150 84" />
          </g>
        </g>
      </g>
      <g {...piece('companions', 50, 150)}>
        <Companion name="nano" place="translate(-50 92) scale(0.3)" />
        <Companion name="lite" place="translate(118 82) scale(0.4)" />
      </g>
      <g {...piece('fleet', 50, 166)}>
        {[0, 1, 2, 3, 4].map((i) => (
          <path key={i} className="small" d={`${outline} ${drawing.core}`} transform={`translate(${-42 + i * 40} 146) scale(0.26)`} />
        ))}
      </g>
    </svg>
  );
}
