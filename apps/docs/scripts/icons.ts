import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { docsDir } from './paths';

/*
 * Draws the app icons in icons/ from the glyph of the brand kit, unchanged, on the dark colour of
 * the brand. Run it only when the glyph changes: it uses sips, which is a part of macOS.
 */
const brand = await readFile(join(docsDir, '../../brand/icons/auris-micro-os-color.svg'), 'utf8');
const glyph = brand.match(/<path[^>]*\/>/)?.[0];
if (!glyph) throw new Error('The brand kit has no glyph');
const folder = join(docsDir, 'icons');
await mkdir(folder, { recursive: true });

/** `scale` is the size of the glyph, which is 100 by 106, on a tile of 512. */
const tile = (scale: number, radius: number) =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">` +
  `<rect width="512" height="512" rx="${radius}" fill="#171923"/>` +
  `<g transform="translate(${256 - 50 * scale} ${256 - 53 * scale}) scale(${scale})">${glyph}</g></svg>\n`;

// Systems cut a maskable icon to their own shape, so its glyph stays in the middle 80%.
const icons = [
  ['app', tile(2.9, 112), [192, 512]],
  ['app-maskable', tile(2.4, 0), [192, 512]],
  ['apple-touch', tile(2.75, 0), [180]],
] as const;
for (const [name, svg, sizes] of icons) {
  const drawing = join(folder, `${name}.svg`);
  await writeFile(drawing, svg);
  for (const size of sizes) {
    const image = join(folder, `${name}-${size}.png`);
    const result = Bun.spawnSync(['sips', '-s', 'format', 'png', '-z', `${size}`, `${size}`, drawing, '--out', image]);
    if (result.exitCode !== 0) throw new Error(`sips could not draw ${name}`);
  }
}
