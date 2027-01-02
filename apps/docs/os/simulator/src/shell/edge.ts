/**
 * The colour behind the page. An installed app on an iPhone paints the strip under the clock with it, and other systems their title
 * bar, so it follows what is at the top of the simulated screen. An `app` that fills a phone is over the `base`.
 */
const colours: { base?: string; app?: string } = {};
export function paintEdge(layer: 'base' | 'app', colour: string | undefined) {
  if (colour) colours[layer] = colour; else delete colours[layer];
  const now = colours.app ?? colours.base ?? '';
  document.documentElement.style.backgroundColor = now;
  let meta = document.querySelector<HTMLMetaElement>('meta[name=theme-color]');
  if (!meta) { meta = document.createElement('meta'); meta.name = 'theme-color'; document.head.append(meta); }
  meta.content = now;
}
