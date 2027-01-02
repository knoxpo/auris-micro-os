import { memo, useId } from 'react';
import { wallpaper } from './tokens.ts';

// Original artwork: two calm horizons under a dawn sky. Only gradients: no image to load and no filter to compute.
// The upper half stays empty for the menu bar, the clock and icon labels.
const HORIZONS = [
  { cx: 1290, cy: 1930, r: 1370, tone: 1, x1: 0.35, y1: 0, x2: 0.5, y2: 0.34 },
  { cx: 260, cy: 2120, r: 1400, tone: 2, x1: 0.55, y1: 0, x2: 0.5, y2: 0.3 },
] as const;

export const Wallpaper = memo(function Wallpaper({ scheme }: { scheme: 'light' | 'dark' }) {
  const { sky, glow, folds, rim } = wallpaper[scheme];
  const id = useId();
  const night = scheme === 'dark';
  return (
    <svg className="wallpaper" viewBox="0 0 1600 1000" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
      <defs>
        <linearGradient id={`${id}s`} x1="0" y1="0" x2="0" y2="1">{sky.map((c, i) => <stop key={c} offset={i / 2} stopColor={c} />)}</linearGradient>
        <radialGradient id={`${id}a`}><stop offset="0" stopColor={folds[0]} stopOpacity="0.8" /><stop offset="1" stopColor={folds[0]} stopOpacity="0" /></radialGradient>
        <radialGradient id={`${id}g`}><stop offset="0" stopColor={glow} stopOpacity={night ? 0.75 : 0.95} /><stop offset="1" stopColor={glow} stopOpacity="0" /></radialGradient>
        {HORIZONS.map(({ cx, cy, r, tone, ...axis }, i) => (
          <g key={cx}>
            <linearGradient id={`${id}l${i}`} {...axis}>
              <stop offset="0" stopColor={folds[tone]} stopOpacity="0.85" /><stop offset="0.5" stopColor={folds[tone]} stopOpacity="0.38" /><stop offset="1" stopColor={folds[tone]} stopOpacity="0" />
            </linearGradient>
            {/* Light caught along the crest. */}
            <radialGradient id={`${id}r${i}`} gradientUnits="userSpaceOnUse" cx={cx} cy={cy} r={r}>
              <stop offset="0.93" stopColor={rim} stopOpacity="0" /><stop offset="0.975" stopColor={rim} stopOpacity={night ? 0.08 : 0.22} /><stop offset="1" stopColor={rim} stopOpacity={night ? 0.3 : 0.8} />
            </radialGradient>
          </g>
        ))}
      </defs>
      <rect width="1600" height="1000" fill={`url(#${id}s)`} />
      <ellipse cx="200" cy="560" rx="900" ry="560" fill={`url(#${id}a)`} />
      <ellipse cx="1240" cy="500" rx="760" ry="420" fill={`url(#${id}g)`} />
      {HORIZONS.map(({ cx, cy, r }, i) => (
        <g key={cx}><circle cx={cx} cy={cy} r={r} fill={`url(#${id}l${i})`} /><circle cx={cx} cy={cy} r={r} fill={`url(#${id}r${i})`} /></g>
      ))}
    </svg>
  );
});
