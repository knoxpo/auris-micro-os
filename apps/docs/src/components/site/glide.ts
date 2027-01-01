interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Where the active marker of a kind of row was in the window, and when that row left the page. */
const before = new Map<string, Box & { left: number; gone: number }>();

/**
 * Two markers for a row of links. The active one stays below the current link, and glides when
 * another becomes current. The ghost is a lighter one below the link under the mouse: it comes out
 * of the active one, glides from link to link, and goes back. They are the pseudo-elements of
 * `row`: styles/base.css draws them from `--active-x`, `-y`, `-w`, `-h` and `--ghost-x` and so on, while
 * `data-active-mark` and `data-ghost-mark` say that they are there.
 * Returns what ends them.
 */
export function glide(row: HTMLElement, items: string, current: string) {
  const all = () => [...row.querySelectorAll<HTMLElement>(items)];
  const boxOf = (item?: HTMLElement): Box | undefined => {
    if (!item?.offsetWidth) return;
    // Not with rectangles: the entries of the menu still move while it opens.
    let [x, y] = [0, 0];
    for (let at: HTMLElement | null = item; at && at !== row; at = at.offsetParent as HTMLElement | null) {
      x += at.offsetLeft;
      y += at.offsetTop;
    }
    return { x, y, w: item.offsetWidth, h: item.offsetHeight };
  };
  const write = (mark: 'active' | 'ghost', { x, y, w, h }: Box) => {
    for (const [name, value] of Object.entries({ x, y, w, h }))
      row.style.setProperty(`--${mark}-${name}`, `${value}px`);
  };
  /** A marker that was not there yet starts at `from`, and glides from there. */
  const show = (mark: 'active' | 'ghost', box: Box, from = box) => {
    const state = `data-${mark}-mark`;
    if (!row.hasAttribute(state)) {
      row.setAttribute(state, 'still');
      write(mark, from);
      void row.offsetWidth;
    }
    write(mark, box);
    row.setAttribute(state, 'on');
  };

  let hovered: HTMLElement | undefined;
  const place = () => {
    const active = boxOf(all().find((each) => each.matches(current) || each.querySelector(current)));
    if (active) {
      const { left } = row.getBoundingClientRect();
      // The pages outside the docs have a header each. The marker goes on where the last one was.
      const last = before.get(items);
      const follows = last && performance.now() - last.gone < 500;
      show('active', active, follows ? { ...last, x: last.left + last.x - left } : active);
      before.set(items, { ...active, left, gone: 0 });
    } else row.removeAttribute('data-active-mark');

    const ghost = hovered && row.contains(hovered) ? boxOf(hovered) : undefined;
    if (ghost) show('ghost', ghost, active);
    else {
      row.removeAttribute('data-ghost-mark');
      if (active) write('ghost', active);
    }
  };
  const over = ({ target, pointerType }: PointerEvent) => {
    if (pointerType === 'touch') return;
    const item = all().find((each) => each.contains(target as Node));
    // Between two links, it stays where it is.
    if (!item || item === hovered) return;
    hovered = item;
    place();
  };
  const leave = () => {
    hovered = undefined;
    place();
  };

  row.addEventListener('pointerover', over);
  row.addEventListener('pointerleave', leave);
  const pages = new MutationObserver(place);
  pages.observe(row, { subtree: true, childList: true, attributeFilter: ['class', 'aria-current', 'data-active'] });
  // The names get their width with the font.
  const sizes = new ResizeObserver(place);
  for (const each of [row, ...all()]) sizes.observe(each);
  place();
  return () => {
    row.removeEventListener('pointerover', over);
    row.removeEventListener('pointerleave', leave);
    pages.disconnect();
    sizes.disconnect();
    const last = before.get(items);
    if (last) last.gone = performance.now();
  };
}
