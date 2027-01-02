// The only place with literal interface colours. Renderer-independent: themeVars() is the CSS adapter.

export interface Palette {
  canvas: string; surface: string; raised: string; sunken: string;
  /** Page behind grouped settings, and the cards on it. */
  leaf: string; card: string;
  text: string; secondary: string; muted: string; line: string;
  success: string; warning: string; danger: string; focus: string;
}

/** Neutral surfaces, so colour comes from the wallpaper, the icons and the accent. */
export const palettes: Record<'light' | 'dark', Palette> = {
  light: {
    canvas: '#E9EDF2', surface: '#F5F6F8', raised: '#FFFFFF', sunken: '#ECEEF1', leaf: '#F5F6F8', card: '#FFFFFF',
    text: '#15181C', secondary: '#454B54', muted: '#5F6670', line: '#E3E6EB',
    success: '#1E6E49', warning: '#845309', danger: '#B3263A', focus: '#0B6FB8',
  },
  dark: {
    canvas: '#0E121A', surface: '#272B31', raised: '#1E2126', sunken: '#15181D', leaf: '#1E2126', card: '#2A2E35',
    text: '#F4F5F7', secondary: '#C3C7CE', muted: '#A2A8B2', line: '#383D45',
    success: '#6FD6A0', warning: '#F2C36E', danger: '#FF8F9C', focus: '#6CC8FF',
  },
};

/** Each accent is [fill, text on fill]. tests/tokens.test.ts rejects any that is not readable. */
export const accents = {
  glacier: { label: 'Glacier', light: ['#08748A', '#FFFFFF'], dark: ['#3CC4DA', '#04252C'] },
  azurite: { label: 'Azurite', light: ['#2460D8', '#FFFFFF'], dark: ['#72A8FF', '#081C3A'] },
  malachite: { label: 'Malachite', light: ['#1B7551', '#FFFFFF'], dark: ['#4CCB90', '#04251A'] },
  copper: { label: 'Copper', light: ['#AB4A12', '#FFFFFF'], dark: ['#F59B66', '#341706'] },
  garnet: { label: 'Garnet', light: ['#B92B57', '#FFFFFF'], dark: ['#F583A3', '#3B0B1C'] },
} as const satisfies Record<string, { label: string; light: readonly [string, string]; dark: readonly [string, string] }>;
export type Accent = keyof typeof accents;

/** The wallpaper, here because glass and the status bar are checked against it. */
export const wallpaper = {
  light: { sky: ['#D6E8F7', '#E4EEF8', '#F8EBE2'], glow: '#FFDCCB', folds: ['#A9D2F3', '#9CC8F2', '#8DB9EC'], rim: '#FFFFFF' },
  dark: { sky: ['#0C1526', '#14243F', '#21395A'], glow: '#8A5548', folds: ['#1D4E75', '#21527F', '#1E447A'], rim: '#BFDDF7' },
} as const;

export const materials = {
  adaptive: { label: 'Adaptive', opacity: 0, blur: 1, tint: 0.05 },
  clear: { label: 'Clear', opacity: -25, blur: 0.5, tint: 0 },
  frosted: { label: 'Frosted', opacity: 8, blur: 1.4, tint: 0 },
  tinted: { label: 'Tinted', opacity: 10, blur: 1, tint: 0.16 },
  matte: { label: 'Matte', opacity: 32, blur: 0, tint: 0.03 },
  solid: { label: 'Solid', opacity: 100, blur: 0, tint: 0 },
} as const;
export type Material = keyof typeof materials;

export type DockEdge = 'bottom' | 'left' | 'right' | 'top';
export interface Preferences {
  mode: 'system' | 'light' | 'dark';
  accent: Accent;
  material: Material;
  glassOpacity: number;
  blur: number;
  shadow: 'subtle' | 'regular' | 'none';
  density: 'auto' | 'compact' | 'regular' | 'comfortable';
  motion: 'system' | 'full' | 'reduced';
  contrast: 'system' | 'standard' | 'increased';
  transparency: 'system' | 'full' | 'reduced';
  wallpaper: 'dawn' | 'solid';
  dock: DockEdge;
  /** Phone only: every app on the home screen, or in a drawer. */
  apps: 'home' | 'drawer';
  /** Phone only: a bar to swipe, or buttons for back, home and recent apps. */
  navigation: 'gestures' | 'buttons';
  /** Apps that stay in the dock when they are not running. */
  pins: readonly string[];
  /** Bends what lies behind the edges of glass. Needs Chrome or Edge. */
  refraction: boolean;
  /** Turns off motion, blur, transparency and shadows together, without touching the choices above. */
  saving: boolean;
  /** Do not disturb. */
  quiet: boolean;
  /** Dims the simulated screen only. */
  brightness: number;
  /** Simulated. Nothing plays sound yet. */
  volume: number;
  wifi: boolean;
}
export const defaultPreferences: Preferences = {
  mode: 'system', accent: 'glacier', material: 'adaptive', glassOpacity: 30, blur: 55, shadow: 'subtle',
  density: 'auto', motion: 'system', contrast: 'system', transparency: 'system', wallpaper: 'dawn', dock: 'bottom',
  apps: 'home', navigation: 'gestures',
  pins: ['files', 'editor', 'terminal', 'monitor', 'settings'],
  refraction: true, saving: false, quiet: false, brightness: 100, volume: 60, wifi: true,
};

/** What the browser reports. Used wherever a preference is set to "system" or "auto". */
export interface Environment {
  dark: boolean; reducedMotion: boolean; moreContrast: boolean; reducedTransparency: boolean; touch: boolean;
}

type Rgb = [number, number, number];
const rgb = (hex: string): Rgb => [1, 3, 5].map((i) => Number.parseInt(hex.slice(i, i + 2), 16)) as Rgb;
const hex = (c: Rgb) => `#${c.map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')}`;
/** `amount` of `top` over `base`. */
export const mix = (top: string, base: string, amount: number) => {
  const [a, b] = [rgb(top), rgb(base)];
  return hex(a.map((v, i) => v * amount + b[i]! * (1 - amount)) as Rgb);
};
const luminance = (color: string) => {
  const [r, g, b] = rgb(color).map((v) => {
    const s = v / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  }) as Rgb;
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
export const contrast = (a: string, b: string) => {
  const [x, y] = [luminance(a), luminance(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
};

export function resolveTheme(prefs: Preferences, env: Environment) {
  const scheme = prefs.mode === 'system' ? (env.dark ? 'dark' : 'light') : prefs.mode;
  const high = prefs.contrast === 'increased' || (prefs.contrast === 'system' && env.moreContrast);
  const opaque = prefs.transparency === 'reduced' || (prefs.transparency === 'system' && env.reducedTransparency);
  const reducedMotion = prefs.saving || prefs.motion === 'reduced' || (prefs.motion === 'system' && env.reducedMotion);
  const base = palettes[scheme];
  // High contrast moves every text role up one step and turns hairlines into real edges.
  const palette: Palette = high
    ? { ...base, secondary: base.text, muted: base.secondary, line: base.muted }
    : base;
  const [accent, onAccent] = accents[prefs.accent][scheme];

  const material = materials[opaque || high || prefs.saving ? 'solid' : prefs.material];
  const floatTint = mix(accent, palette.raised, material.tint);
  const backdrops = [...wallpaper[scheme].sky, ...wallpaper[scheme].folds, wallpaper[scheme].glow, palette.canvas, palette.surface, palette.raised, palette.sunken, palette.leaf, palette.card];
  // The dock carries icons only, so it may be as clear as the user likes.
  const dockOpacity = Math.min(100, Math.max(0, prefs.glassOpacity + material.opacity));
  // Glass with text on it has a legibility floor: raise opacity until secondary text passes over every backdrop.
  let opacity = dockOpacity;
  while (opacity < 100 && backdrops.some((b) => contrast(palette.secondary, mix(floatTint, b, opacity / 100)) < 4.5)) opacity++;

  // With little or no blur, words behind the glass would be as sharp as the words on it.
  const blur = dockOpacity === 100 ? 0 : Math.round((prefs.blur / 100) * 44 * material.blur);
  if (blur < 8) opacity = Math.max(opacity, 97);

  const density = prefs.density === 'auto' ? (env.touch ? 'comfortable' : 'regular') : prefs.density;
  return {
    scheme, palette, accent, onAccent, high, reducedMotion, density, floatTint, backdrops,
    solid: opaque || high,
    dockOpacity,
    floatOpacity: opacity,
    blur,
    selection: mix(accent, palette.surface, scheme === 'light' ? 0.13 : 0.24),
  } as const;
}
export type Theme = ReturnType<typeof resolveTheme>;

export function themeVars(theme: Theme, prefs: Preferences): Record<`--${string}`, string> {
  const { palette } = theme;
  const control = { compact: 28, regular: 32, comfortable: 44 }[theme.density];
  const light = theme.scheme === 'light';
  const strength = { none: 0, subtle: 1, regular: 1.5 }[prefs.saving ? 'none' : prefs.shadow];
  /** Shadows are blue-grey, like the light they block. Each layer is [y, blur, spread, alpha]. */
  const shadow = (...layers: [number, number, number, number][]) =>
    layers.map(([y, blur, spread, alpha]) => `0 ${y}px ${blur}px ${spread}px rgb(${light ? '24 48 76' : '0 4 12'} / ${(alpha * strength).toFixed(3)})`).join(', ');
  const high = (normal: string) => (theme.high ? palette.text : normal);
  return {
    ...Object.fromEntries(Object.entries(palette).map(([name, value]) => [`--p-${name}`, value])),
    '--p-accent': theme.accent,
    '--p-on-accent': theme.onAccent,
    '--p-selection': theme.selection,
    '--p-float': `rgb(${rgb(theme.floatTint).join(' ')} / ${theme.floatOpacity}%)`,
    '--p-dock': `rgb(${rgb(theme.floatTint).join(' ')} / ${theme.dockOpacity}%)`,
    '--p-float-solid': theme.floatTint,
    '--p-blur': `${theme.blur}px`,
    // Edges are light, not lines: a bright top edge, a hairline inside and a faint one outside.
    '--p-lit': theme.high ? 'transparent' : light ? 'rgb(255 255 255 / 70%)' : 'rgb(255 255 255 / 11%)',
    '--p-lit-2': theme.high ? 'transparent' : light ? 'rgb(255 255 255 / 28%)' : 'rgb(255 255 255 / 5%)',
    '--p-hair': high(light ? 'rgb(18 32 46 / 9%)' : 'rgb(255 255 255 / 9%)'),
    // Without shadows the outline alone has to separate one surface from the next.
    '--p-outline': high(strength ? (light ? 'rgb(18 32 46 / 11%)' : 'rgb(0 0 0 / 42%)') : light ? 'rgb(18 32 46 / 28%)' : 'rgb(255 255 255 / 22%)'),
    '--p-bezel': light ? '#1B1E23' : '#3A3E45',
    '--p-desk': light ? '#D9DFE6' : '#050608',
    '--p-thumb': light ? '#FFFFFF' : mix(palette.text, palette.raised, 0.26),
    '--p-shadow-window': light ? shadow([1, 2, 0, 0.04], [8, 22, -6, 0.08], [24, 56, -18, 0.15]) : shadow([1, 2, 0, 0.14], [8, 22, -6, 0.2], [24, 56, -18, 0.28]),
    '--p-shadow-float': light ? shadow([1, 2, 0, 0.03], [6, 18, -6, 0.09]) : shadow([1, 2, 0, 0.12], [6, 18, -6, 0.2]),
    '--p-control': `${control}px`,
    '--p-body': theme.density === 'comfortable' ? '1rem' : '0.875rem',
    '--p-motion': theme.reducedMotion ? '0' : '1',
  };
}
