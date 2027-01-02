import { type ReactNode, type SVGProps, useId } from 'react';

const MARK =
  'M 31 0 H 77 C 75 11 84 18 94 18 H 100 V 78 C 100 94 88 106 72 106 H 28 C 12 106 0 94 0 78 V 31 C 0 14 14 0 31 0 Z M 36 22 C 27 22 21 29 21 37 V 69 C 21 78 27 84 36 84 H 64 C 73 84 79 78 79 69 V 37 C 79 29 73 22 64 22 Z M 36 57 H 43 C 46.5 57 49 60 49 63 V 70 C 49 74 46.5 76 43 76 H 36 C 32.5 76 30 73.5 30 70 V 63 C 30 60 32.5 57 36 57 Z';

/** The Auris glyph, unmodified, in the brand kit's two approved monochrome colours (mono-dark, mono-light). */
export const AurisMark = ({ size = 24 }: { size?: number }) => (
  <svg className="auris-mark" viewBox="0 0 100 106" width={size} height={size * 1.06} aria-hidden="true">
    <path fillRule="evenodd" d={MARK} />
  </svg>
);

/**
 * One family, drawn on a 48 unit grid so that edges land on whole pixels at the Dock's size. Light comes from straight above.
 * Their artwork colours are a documented exception to the "tokens only" colour rule.
 * `tile` runs from top to bottom. `deep` is the colour of everything in shade. `lit` is the gradient of a white surface.
 */
interface Art { tile: [string, string]; deep: string; draw: (deep: string, lit: string) => ReactNode }
const line = { fill: 'none', strokeWidth: 4, strokeLinecap: 'round', strokeLinejoin: 'round' } as const;
/** One layer of a glyph with its contact shadow: two offset copies, which cost less than a blur filter. */
const Layer = ({ shade, ...path }: SVGProps<SVGPathElement> & { shade: string }) => (
  <>
    {[[1.2, .14], [.5, .24]].map(([y, opacity]) => (
      <path key={y} {...path} transform={`translate(0 ${y})`} opacity={opacity} fill={path.fill === 'none' ? 'none' : shade} stroke={path.stroke && shade} />
    ))}
    <path {...path} />
  </>
);
/** Shared by the Files icon and the folders in its lists. */
const FOLDER = {
  back: 'M10 15a4 4 0 0 1 4-4h5.8a4 4 0 0 1 2.8 1.2L24.4 14H34a4 4 0 0 1 4 4v14H10Z',
  sheet: 'M13 19a2 2 0 0 1 2-2h18a2 2 0 0 1 2 2v12H13Z',
  front: 'M10 25a4 4 0 0 1 4-4h20a4 4 0 0 1 4 4v8a4 4 0 0 1-4 4H14a4 4 0 0 1-4-4Z',
};
const ART: Record<string, Art> = {
  files: {
    tile: ['#55BDF8', '#1273DE'], deep: '#063F94',
    draw: (deep, lit) => (
      <>
        <Layer shade={deep} d={FOLDER.back} fill="#0D57BC" />
        <Layer shade={deep} d={FOLDER.sheet} fill="#B5DCFB" />
        <Layer shade={deep} d={FOLDER.front} fill={lit} />
      </>
    ),
  },
  editor: {
    tile: ['#FF92A0', '#D93A63'], deep: '#7A0F31',
    draw: (deep, lit) => (
      <>
        <Layer shade={deep} d="M11 14a4 4 0 0 1 4-4h14a4 4 0 0 1 4 4v20a4 4 0 0 1-4 4H15a4 4 0 0 1-4-4Z" fill={lit} />
        <path d="M16 17h12M16 22h7" {...line} strokeWidth="2" stroke="#E58FA3" />
        <Layer shade={deep} d="M22 34l1.6-5.8L34.1 17.7a2.97 2.97 0 0 1 4.2 4.2L27.8 32.4Z" fill="#3B4252" />
        <path d="m24.7 28.7 9.9-9.9" {...line} strokeWidth="1" stroke="#fff" strokeOpacity=".35" />
      </>
    ),
  },
  terminal: {
    tile: ['#4A5366', '#151A24'], deep: '#000308',
    draw: (deep, lit) => (
      <>
        <Layer shade={deep} d="m12 15 9 9-9 9" {...line} stroke={lit} />
        <Layer shade={deep} d="M25 33h11" {...line} stroke="#5FE3BD" />
      </>
    ),
  },
  settings: {
    tile: ['#ECF0F5', '#A3B0C3'], deep: '#36455B',
    draw: (deep) => (
      <>
        {[[14, 29], [24, 19], [34, 24]].map(([x, y]) => (
          <g key={x}>
            <path d={`M${x} 12v24`} {...line} stroke={deep} strokeOpacity=".28" />
            <path d={`M${x} ${y}V36`} {...line} stroke="#5A6C86" />
            <Layer shade={deep} d={`M${x! - 4.5} ${y}a4.5 4.5 0 0 1 9 0a4.5 4.5 0 0 1-9 0Z`} fill="#fff" />
          </g>
        ))}
      </>
    ),
  },
  monitor: {
    tile: ['#4FD9A0', '#0B8F70'], deep: '#02503F',
    draw: (deep, lit) => (
      <>
        <path d="M14.8 35.2a13 13 0 1 1 18.4 0" {...line} stroke={deep} strokeOpacity=".4" />
        <Layer shade={deep} d="M14.8 35.2A13 13 0 0 1 29 14" {...line} stroke={lit} />
        <Layer shade={deep} d="M20.95 24.73 27.65 17.23 27.05 27.27a3.3 3.3 0 1 1-6.1-2.54Z" fill={lit} />
      </>
    ),
  },
};

/** The corner eases into the sides instead of meeting them at a joint, so it is not a plain rounded rectangle. */
const TILE = 'M17.56 1h12.88c5.8 0 8.7 0 10.91 1.13a10.35 10.35 0 0 1 4.52 4.52C47 8.86 47 11.76 47 17.56v12.88c0 5.8 0 8.7-1.13 10.91a10.35 10.35 0 0 1-4.52 4.52C39.14 47 36.24 47 30.44 47H17.56c-5.8 0-8.7 0-10.91-1.13a10.35 10.35 0 0 1-4.52-4.52C1 39.14 1 36.24 1 30.44V17.56c0-5.8 0-8.7 1.13-10.91a10.35 10.35 0 0 1 4.52-4.52C8.86 1 11.76 1 17.56 1Z';
export function AppIcon({ id, size = 48 }: { id: string; size?: number }) {
  const { tile, deep, draw } = ART[id] ?? ART.settings!;
  // Unique per copy: a gradient defined inside a hidden window paints nothing elsewhere.
  const key = useId();
  return (
    <svg className="app-icon" viewBox="0 0 48 48" width={size} height={size} aria-hidden="true">
      <defs>
        <linearGradient id={`${key}t`} x2="0" y2="1"><stop stopColor={tile[0]} /><stop offset="1" stopColor={tile[1]} /></linearGradient>
        <linearGradient id={`${key}l`} gradientUnits="userSpaceOnUse" x1="0" y1="12" x2="0" y2="38"><stop stopColor="#fff" /><stop offset="1" stopColor={`color-mix(in srgb, ${tile[0]} 22%, #fff)`} /></linearGradient>
        <linearGradient id={`${key}e`} x2="0" y2="1"><stop stopColor={`color-mix(in srgb, ${tile[0]}, #fff)`} /><stop offset=".3" stopColor={`color-mix(in srgb, ${tile[0]} 70%, ${tile[1]})`} /><stop offset=".7" stopColor={`color-mix(in srgb, ${tile[0]} 30%, ${tile[1]})`} /><stop offset="1" stopColor={`color-mix(in srgb, ${tile[1]} 62%, ${deep})`} /></linearGradient>
      </defs>
      {/* The rim is a full tile under a smaller one: a stroke on top would let the dark tile bleed through the curved edge. */}
      <path d={TILE} fill={`url(#${key}e)`} />
      <path d={TILE} fill={`url(#${key}t)`} transform="translate(.48 .48) scale(.98)" />
      {draw(deep, `url(#${key}l)`)}
    </svg>
  );
}

const typeColour: Record<string, string> = { md: '#2460D8', csv: '#1B7551', json: '#AB4A12' };
/** Folder and document art for file lists. The folder takes the accent colour. */
export function FileArt({ folder, type = '', size }: { folder: boolean; type?: string; size: number }) {
  const key = useId();
  return (
    <svg className="file-art" viewBox="0 0 64 64" width={size} height={size} aria-hidden="true">
      <defs>
        <linearGradient id={`${key}f`} x1="0" y1="0" x2="0" y2="1"><stop className="folder-top" /><stop offset="1" className="folder-bottom" /></linearGradient>
        <linearGradient id={`${key}s`} x1="0" y1="0" x2="0" y2="1"><stop stopColor="#FFFFFF" /><stop offset="1" stopColor="#F0F3F7" /></linearGradient>
      </defs>
      {folder ? (
        <g transform="translate(-13 -11.4) scale(1.875)">
          <path d={FOLDER.back} className="folder-back" />
          <path d={FOLDER.sheet} fill="#fff" fillOpacity=".9" />
          <path d={FOLDER.front} fill={`url(#${key}f)`} />
          <path d="M13 21.4h22" stroke="#fff" strokeOpacity=".6" strokeWidth=".7" strokeLinecap="round" />
        </g>
      ) : (
        <>
          <path d="M14 12c0-3.300 2.200-5.500 5.500-5.500H37L50 19.500V52c0 3.300-2.200 5.500-5.500 5.500h-25c-3.300 0-5.500-2.200-5.500-5.500Z" fill={`url(#${key}s)`} />
          <path d="M37 6.500V15c0 2.800 1.700 4.500 4.500 4.500H50Z" fill="#DDE2E9" />
          {size > 30 && <path d="M21 28h20M21 34h13" stroke="#D3D9E1" strokeWidth="2" strokeLinecap="round" />}
          {size > 30 && <text x="21" y="49" className="sheet-type" fill={typeColour[type] ?? '#5A616B'}>{type}</text>}
        </>
      )}
    </svg>
  );
}
