import { expect, test } from 'bun:test';
import { type Accent, accents, contrast, defaultPreferences, type Environment, type Material, materials, mix, resolveTheme, wallpaper } from '../src/prism/tokens.ts';

const env: Environment = { dark: false, reducedMotion: false, moreContrast: false, reducedTransparency: false, touch: false };

test('contrast matches known WCAG values', () => {
  expect(contrast('#000000', '#FFFFFF')).toBeCloseTo(21, 5);
  expect(contrast('#767676', '#FFFFFF')).toBeCloseTo(4.54, 2);
});

test('every theme, accent and material is readable, including glass over the wallpaper', () => {
  const failures: string[] = [];
  const need = (what: string, a: string, b: string, min: number) => {
    const ratio = contrast(a, b);
    if (ratio < min) failures.push(`${what}: ${ratio.toFixed(2)} < ${min}`);
  };
  for (const mode of ['light', 'dark'] as const)
    for (const contrastPref of ['standard', 'increased'] as const)
      for (const accent of Object.keys(accents) as Accent[])
        for (const material of Object.keys(materials) as Material[])
          for (const glassOpacity of [0, 62, 100]) {
            const t = resolveTheme({ ...defaultPreferences, mode, accent, material, glassOpacity, contrast: contrastPref }, env);
            const p = t.palette;
            const at = `${mode}/${contrastPref}/${accent}/${material}/${glassOpacity}`;
            for (const bg of ['surface', 'raised', 'sunken', 'leaf', 'card'] as const) {
              for (const fg of ['text', 'secondary', 'muted', 'success', 'warning', 'danger'] as const)
                need(`${at} ${fg} on ${bg}`, p[fg], p[bg], 4.5);
              need(`${at} focus on ${bg}`, p.focus, p[bg], 3);
              need(`${at} accent on ${bg}`, t.accent, p[bg], 3);
            }
            need(`${at} text on accent`, t.onAccent, t.accent, 4.5);
            need(`${at} text on selection`, p.text, t.selection, 4.5);
            need(`${at} muted on selection`, p.secondary, t.selection, 4.5);
            // The menu bar, status bar and home screen labels sit straight on the wallpaper.
            for (const sky of [...wallpaper[mode].sky, ...wallpaper[mode].folds, wallpaper[mode].glow, p.canvas]) need(`${at} text on sky ${sky}`, p.text, sky, 4.5);
            if (t.blur < 8 && t.floatOpacity < 97) failures.push(`${at}: text behind unblurred glass shows through`);
            for (const backdrop of t.backdrops) {
              const glass = mix(t.floatTint, backdrop, t.floatOpacity / 100);
              need(`${at} glass text over ${backdrop}`, p.text, glass, 4.5);
              need(`${at} glass label over ${backdrop}`, p.secondary, glass, 4.5);
            }
          }
  expect(failures).toEqual([]);
});

test('accessibility settings win over cosmetic ones', () => {
  const t = resolveTheme({ ...defaultPreferences, material: 'clear', glassOpacity: 0, transparency: 'reduced' }, env);
  expect([t.floatOpacity, t.blur]).toEqual([100, 0]);
  expect(resolveTheme(defaultPreferences, { ...env, reducedMotion: true }).reducedMotion).toBe(true);
  expect(resolveTheme({ ...defaultPreferences, motion: 'full' }, { ...env, reducedMotion: true }).reducedMotion).toBe(false);
});
