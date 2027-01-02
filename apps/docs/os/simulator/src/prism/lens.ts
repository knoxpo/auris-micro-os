import { type RefObject, useLayoutEffect } from 'react';

/**
 * Liquid glass: the edge of a surface is a curved lens, so what lies behind it bends there and stays straight in the middle.
 * `backdrop-filter: blur() var(--lens)` applies it, so the rim is exactly as frosted as the middle.
 * Its map holds, for each pixel, where the light really comes from. Grey means straight through, because grey is the one colour
 * that every display profile leaves alone. A wide-colour screen shifts all others a little.
 */

/** Only Chromium can run an SVG filter on a backdrop. Others accept the syntax and draw nothing, so support cannot be asked for. */
export const canRefract = typeof navigator !== 'undefined' && /Chrom(e|ium)\//.test(navigator.userAgent);

/** How far light is bent at `t`, from 0 at the rim to 1 where the glass becomes flat. Snell's law on a rounded bevel, scaled to 0..1. */
export function bend(t: number) {
  if (t >= 1) return 0;
  const u = 1 - Math.max(t, 0.02);
  const height = (1 - u ** 4) ** 0.25;
  const slope = (u / height) ** 3;
  const arriving = Math.atan(slope);
  const lateral = (at: number) => Math.tan(at - Math.asin(Math.sin(at) / 1.5)) * (0.35 + height);
  return Math.min(1, lateral(arriving) / 0.95);
}

function drawMap(width: number, height: number, radius: number, bevel: number) {
  const canvas = document.createElement('canvas');
  [canvas.width, canvas.height] = [width, height];
  const context = canvas.getContext('2d')!;
  const image = context.createImageData(width, height);
  const out = image.data;
  for (let y = 0; y < height; y++) {
    const edgeRow = y < bevel || y >= height - bevel;
    for (let x = 0; x < width; x++) {
      const i = (y * width + x) * 4;
      out[i] = out[i + 1] = out[i + 2] = 128; out[i + 3] = 255;
      if (!edgeRow && x >= bevel && x < width - bevel) { continue; }
      // Distance to the rounded rectangle's edge, and the direction to it.
      const [px, py] = [x + 0.5 - width / 2, y + 0.5 - height / 2];
      const [qx, qy] = [Math.abs(px) - width / 2 + radius, Math.abs(py) - height / 2 + radius];
      const corner = qx > 0 && qy > 0;
      const length = Math.hypot(qx, qy);
      const inside = radius - (corner ? length : Math.max(qx, qy));
      const [nx, ny] = corner ? [qx / length, qy / length] : qx > qy ? [1, 0] : [0, 1];
      const amount = bend(inside / bevel) * 127;
      out[i] = 128 - Math.sign(px) * nx * amount;
      out[i + 1] = 128 - Math.sign(py) * ny * amount;
    }
  }
  context.putImageData(image, 0, 0);
  return canvas.toDataURL();
}

const SVG = 'http://www.w3.org/2000/svg';
let defs: SVGSVGElement | undefined;
let count = 0;

/** Gives the element a lens that fits it, or none with `null`. `bevel` is the width of the curved rim and `strength` how far it bends, in pixels. */
export function useLens(ref: RefObject<HTMLElement | null>, lens: { bevel: number; strength: number } | null) {
  const { bevel = 0, strength = 0 } = lens ?? {};
  useLayoutEffect(() => {
    const el = ref.current;
    if (!canRefract || !el) return;
    if (!strength) { el.style.removeProperty('--lens'); return; }
    if (!defs) {
      defs = document.createElementNS(SVG, 'svg');
      defs.setAttribute('style', 'position:absolute;width:0;height:0');
      defs.setAttribute('aria-hidden', 'true');
      document.body.append(defs);
    }
    const id = `lens-${++count}`;
    const make = (name: string, attributes: Record<string, string | number>, ...children: Element[]) => {
      const node = document.createElementNS(SVG, name);
      for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, String(value));
      node.append(...children);
      return node;
    };
    const map = make('feImage', { x: 0, y: 0, preserveAspectRatio: 'none', result: 'map' });
    const filter = make('filter', { id, filterUnits: 'userSpaceOnUse', x: 0, y: 0, 'color-interpolation-filters': 'sRGB' },
      map, make('feDisplacementMap', { in: 'SourceGraphic', in2: 'map', scale: strength * 2, xChannelSelector: 'R', yChannelSelector: 'G' }));
    defs.append(filter);
    let later = 0;
    const redraw = () => {
      const [width, height] = [el.offsetWidth, el.offsetHeight];
      if (width && height) map.setAttribute('href', drawMap(width, height, Math.min(Number.parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0, width / 2, height / 2), bevel));
    };
    const fit = () => {
      for (const node of [filter, map]) { node.setAttribute('width', String(el.offsetWidth)); node.setAttribute('height', String(el.offsetHeight)); }
      // While a size is changing the last map is stretched, which is free. It is drawn again once the size rests.
      clearTimeout(later);
      if (map.hasAttribute('href')) later = window.setTimeout(redraw, 90); else redraw();
    };
    const sizes = new ResizeObserver(fit);
    sizes.observe(el);
    fit();
    el.style.setProperty('--lens', `url(#${id})`);
    // A copy playing an exit may still be using the filter.
    return () => { clearTimeout(later); sizes.disconnect(); setTimeout(() => filter.remove(), 400); };
  }, [bevel, strength]);
}
