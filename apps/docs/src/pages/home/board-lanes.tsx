import { type RefObject, useEffect, useRef, useState } from 'react';
import { onIntro, waiting } from '@/components/processor/intro';
import { bundle, draw, type Outlet, type Outlets, out, type Point, route } from '@/lib/lanes';

/** One lane, and the stretch of the page over which the light runs along it. */
interface Lane {
  path: string;
  from: number;
  to: number;
  /** A bridge of the layers: it has its own drawing, so only the light is added. */
  bridge?: boolean;
  /** It comes out of the circuit at the top. Without a circuit, it fades in there. */
  first?: boolean;
  /** It begins at this pin of the circuit, and turns down at `x`. `points` are the rest of it. */
  pin?: { index: number; x: number; points: Point[] };
}
interface Plan {
  lanes: Lane[];
  pins: Point[];
  /** Where lanes end on the uppermost layer. */
  landings: Point[];
  /** The panels, and how far down the light has to be to reach each. */
  panels: Array<[panel: Element, at: number]>;
  width: number;
  height: number;
  start: number;
  /** The left edge of the picture of the circuit. */
  picture: number;
}

/** The lanes come up where the circuit fades out. */
const FADE = 72;
/** Below this width the headings leave no room beside them, and two lanes run along the edge. */
const WIDE = 896;

/** The path of a lane that begins at a pin. */
const fromPin = ({ x, points }: NonNullable<Lane['pin']>, [pin, beyond]: Outlet, left: number, size: number) =>
  draw([...out([[pin[0] + left, pin[1]], [beyond[0] + left, beyond[1]]], x), ...points], size);

const cornerOf = (width: number) => (width >= WIDE ? 12 : 8);

function plan(root: HTMLElement, circuit: Outlet[] | null): Plan | null {
  const origin = root.getBoundingClientRect();
  const box = (element: Element) => {
    const { left, right, top, bottom, width } = element.getBoundingClientRect();
    return {
      element,
      left: left - origin.left,
      right: right - origin.left,
      top: top - origin.top,
      bottom: bottom - origin.top,
      middle: left - origin.left + width / 2,
    };
  };
  type Box = ReturnType<typeof box>;
  /** Where a part of the layers is in the open chip, also while the chip is closed. */
  const inStack = (element: SVGGraphicsElement): Box => {
    const svg = element.ownerSVGElement as SVGSVGElement;
    const place = box(svg);
    const scale = (place.right - place.left) / svg.viewBox.baseVal.width;
    const { x, y, width: w, height: h } = element.getBBox();
    const left = place.left + x * scale;
    const top = place.top + y * scale;
    return { element, left, right: left + w * scale, top, bottom: top + h * scale, middle: left + (w * scale) / 2 };
  };
  const parts = (selector: string) => [...root.querySelectorAll<SVGGraphicsElement>(selector)].map(inStack);
  const one = (selector: string) => {
    const found = root.querySelector(selector);
    return found && box(found);
  };
  const all = (selector: string) => [...root.querySelectorAll(selector)].map(box);

  const hero = one('.au-hero');
  const name = one('.au-name');
  const modules = all('.au-module');
  const around = one('.au-ecosystem');
  const emulator = one('.au-emulator');
  const screens = all('.au-emulator > *');
  const layers = one('.au-layers');
  const slabs = parts('.au-layers .au-slab .top');
  const sides = parts('.au-layers .au-slab .side');
  const text = one('.au-layers-main > :last-child');
  const boards = one('.au-boards > .au-dark');
  const choice = one('.au-boards-ways > button');
  const numbers = all('.au-panels[data-count="3"] > *');
  const family = all('.au-family > *');
  const rivals = one('.au-rivals');
  const closing = one('.au-closing');
  if (!hero || !name || modules.length !== 5 || !around || !emulator || !layers || !text || !boards || !choice || !rivals || !closing) return null;
  if (!slabs.length || !sides.length || !numbers.length || !family.length) return null;

  const width = origin.width;
  const height = origin.height;
  const wide = width >= WIDE;
  const count = wide ? 4 : 2;
  const pitch = wide ? 9 : 7;
  const picture = one('.au-scene')?.left ?? 0;
  // The lanes turn down one after the other, the first one right below the last pin.
  const outlets = circuit?.slice(0, count);
  const below = outlets && outlets[count - 1][0][0] + picture + ((count - 1) / 2) * pitch;
  const beside = wide && modules[1].left + (modules[2].right - modules[1].left) * 0.5 < (below ?? 0) - 60;
  // Straight down the page from the circuit, if it stands beside the text and not below it.
  const corridor = !wide
    ? width - 10
    : below && beside && getComputedStyle(root.querySelector('.au-gap') ?? root).display === 'none'
      ? Math.min(below, modules[2].right - 48)
      : modules[1].left + (modules[2].right - modules[1].left) * 0.8;
  /** Where lanes meet a panel that they do not spread over. */
  const port = wide ? corridor : closing.right - 48;

  const lanes: Lane[] = [];
  const pins: Point[] = [];
  const panels: Plan['panels'] = [];
  const row = (xs: number[], y: number): Point[] => xs.map((x) => [x, y]);
  const link = (
    from: Point[],
    to: Point[],
    leave: number,
    enter: number,
    { middle = corridor, first }: { middle?: number; first?: boolean } = {},
  ) => {
    for (const [index, points] of route({ from, to, corridor: middle, leave, enter, pitch }).entries()) {
      const [start, end] = [points[0], points[points.length - 1]];
      if (first && outlets) {
        const pin = { index, x: start[0], points: points.slice(1) };
        const path = fromPin(pin, outlets[index], picture, cornerOf(width));
        lanes.push({ path, from: outlets[index][0][1], to: end[1], first, pin });
      } else lanes.push({ path: draw(points, cornerOf(width)), from: start[1], to: end[1], first });
      if (!first) pins.push([start[0], leave]);
      pins.push([end[0], enter]);
    }
  };
  const reach = (panel: Box) => panels.push([panel.element, panel.top]);

  // Out of the circuit, through the meaning of the name, to the system and its parts.
  const start = hero.bottom - FADE;
  const begin = row(bundle(below ?? (wide ? corridor : width * 0.7), count, pitch), start);
  const through = (y: number) => row(bundle(port, count, pitch), y);
  link(begin, through(name.top), hero.bottom, name.top, { first: true });
  reach(name);
  const [micro, kernel, cli, ota, connect] = modules;
  if (wide) {
    link(through(name.bottom), through(micro.top), name.bottom, micro.top);
    for (const [above, below] of [[micro, kernel], [micro, cli], [kernel, ota], [cli, connect], [ota, around], [connect, around]]) {
      const narrow = below === around ? above : below;
      const xs = [0.3, 0.7].flatMap((share) =>
        bundle(narrow.left + (narrow.right - narrow.left) * share, 2, pitch),
      );
      for (const x of xs) {
        lanes.push({ path: `M${x} ${above.bottom}V${below.top}`, from: above.bottom, to: below.top });
        pins.push([x, above.bottom], [x, below.top]);
      }
    }
  } else {
    link(through(name.bottom), through(micro.top), name.bottom, micro.top);
    const column = [...modules, around];
    for (const [i, above] of column.slice(0, -1).entries()) {
      const below = column[i + 1];
      for (const x of bundle(port, count, pitch)) {
        lanes.push({ path: `M${x} ${above.bottom}V${below.top}`, from: above.bottom, to: below.top });
        pins.push([x, above.bottom], [x, below.top]);
      }
    }
  }
  link(through(around.bottom), through(emulator.top), around.bottom, emulator.top);
  for (const panel of [...modules, around, ...screens]) reach(panel);

  // Onto the uppermost layer. The layers are drawn from the lowest to the uppermost.
  const upper = slabs[slabs.length - 1];
  link(
    row(bundle(port, count, pitch), emulator.bottom),
    row(bundle(upper.middle, count, pitch), upper.top + 20),
    emulator.bottom,
    layers.top,
  );
  const landings = row(bundle(upper.middle, count, pitch), upper.top + 20);
  reach(layers);
  // Down the bridges that there are, and out of the board at the bottom.
  for (const bridge of parts('.au-layers .bridge:not([data-planned])'))
    lanes.push({
      path: `M${bridge.middle} ${bridge.top}V${bridge.bottom}`,
      from: bridge.top,
      to: bridge.bottom,
      bridge: true,
    });
  const lowest = sides[0];
  // The choices of a board stand above their panel where there is no room beside it.
  const door = choice.top < boards.top - 4 ? choice.top : boards.top;
  // Where the text stands below the drawing, the lanes come out of the panel instead of crossing it.
  const open = text.top < lowest.bottom;
  link(
    open
      ? bundle(lowest.right, count, pitch).map((x) => [x, lowest.bottom - Math.abs(x - lowest.right) * 0.46])
      : row(bundle(port, count, pitch), layers.bottom),
    row(bundle(port, count, pitch), door),
    layers.bottom,
    door,
  );
  reach(boards);

  // One lane for each number, each profile and each column of the footer, where there is room.
  const spread = (boxes: Box[], y: 'top' | 'bottom'): Point[] =>
    wide ? boxes.map((each) => [each.middle, each[y]]) : row(bundle(port, count, pitch), y === 'top' ? boxes[0].top : boxes[boxes.length - 1].bottom);
  const table = numbers[0].element.parentElement as Element;
  const profiles = family[0].element.parentElement as Element;
  const [tableBox, profilesBox] = [box(table), box(profiles)];
  link(
    row(bundle(port, wide ? numbers.length : count, pitch), boards.bottom),
    spread(numbers, 'top').map(([x]) => [x, tableBox.top]),
    boards.bottom,
    tableBox.top,
  );
  reach(tableBox);
  link(
    row(bundle(port, wide ? family.length : count, pitch), tableBox.bottom),
    spread(family, 'top').map(([x]) => [x, profilesBox.top]),
    tableBox.bottom,
    profilesBox.top,
  );
  reach(profilesBox);
  const centre = closing.middle;
  link(
    spread(family, 'bottom').map(([x]) => [x, profilesBox.bottom]),
    row(bundle(port, wide ? family.length : count, pitch), rivals.top),
    profilesBox.bottom,
    rivals.top,
  );
  reach(rivals);
  link(
    row(bundle(centre, count, pitch), rivals.bottom),
    row(bundle(centre, count, pitch), closing.top),
    rivals.bottom,
    closing.top,
    { middle: centre },
  );
  reach(closing);
  return { lanes, pins, landings, panels, width, height, start, picture };
}

/** The length of the bright end of the light. */
const HEAD = 90;

/**
 * The lanes of the circuit at the top go on down the page: into each panel, through the layers and
 * to the last one. The light on them follows the scrolling, and rests when the page does.
 */
export function BoardLanes({ root, outlets }: { root: RefObject<HTMLElement | null>; outlets: Outlets }) {
  const [drawn, setDrawn] = useState<Plan | null>(null);
  const group = useRef<SVGGElement>(null);
  const follow = useRef<() => void>(undefined);

  useEffect(() => {
    const element = root.current;
    if (!element) return;
    let last = '';
    let rest = outlets.rest;
    const measure = () => {
      rest = outlets.rest;
      const next = plan(element, rest);
      const key = next ? JSON.stringify([next.lanes, next.pins]) : '';
      if (key === last) return;
      last = key;
      setDrawn(next);
    };
    measure();
    outlets.changed = () => {
      if (outlets.rest !== rest) measure();
      follow.current?.();
    };
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    for (const panel of element.querySelectorAll('.au-section > :last-child')) observer.observe(panel);
    return () => {
      outlets.changed = undefined;
      observer.disconnect();
    };
  }, [root, outlets]);

  useEffect(() => {
    const element = root.current;
    if (!drawn || !group.current || !element) return;
    const lanes = [...group.current.children].map((child, i) => {
      const [lit, head] = child.querySelectorAll<SVGPathElement>('[data-light]');
      return { ...drawn.lanes[i], lit, head, length: lit.getTotalLength(), shown: -1 };
    });
    // The first lanes stay on their pins while the circuit tilts.
    const pinned = [...group.current.children].flatMap((child, i) => {
      const { pin } = drawn.lanes[i];
      return pin ? [{ pin, paths: child.querySelectorAll('path'), shown: '' }] : [];
    });
    follow.current = () => {
      for (const lane of pinned) {
        const outlet = outlets.now[lane.pin.index];
        const path = outlet && fromPin(lane.pin, outlet, drawn.picture, cornerOf(drawn.width));
        if (!path || path === lane.shown) continue;
        lane.shown = path;
        for (const each of lane.paths) each.setAttribute('d', path);
      }
    };
    follow.current();
    const show = (light: number) => {
      for (const lane of lanes) {
        const size = Math.min(HEAD, lane.length);
        const share = Math.min(1, Math.max(0, (light - lane.from) / (lane.to - lane.from)));
        const place = share * (lane.length + size);
        if (place === lane.shown) continue;
        lane.shown = place;
        // More than the length, which changes a little as the circuit tilts.
        const rest = lane.length + 200;
        const end = share === 1 && lane.pin ? lane.length + 100 : Math.min(place, lane.length);
        const back = Math.max(0, place - size);
        lane.lit.style.strokeDasharray = `${lane.bridge ? 0 : end} ${rest}`;
        lane.head.style.strokeDasharray = `0 ${back} ${Math.max(0, end - back)} ${rest}`;
      }
      for (const [panel, at] of drawn.panels) panel.toggleAttribute('data-powered', light >= at);
    };
    const clear = () => {
      for (const [panel] of drawn.panels) panel.removeAttribute('data-powered');
    };

    const still = matchMedia('(prefers-reduced-motion: reduce)');
    let frame = 0;
    let light = -1;
    /** A little below the middle of the window, and at its lower edge at the end of the page. */
    const goal = () => {
      // The light comes out of the circuit when the opening is over.
      if (waiting()) return 0;
      const page = document.documentElement;
      const room = page.scrollHeight - innerHeight;
      const share = room > 0 ? Math.min(1, Math.max(0, scrollY / room)) : 1;
      return innerHeight * (0.55 + 0.45 * share) - element.getBoundingClientRect().top;
    };
    const move = () => {
      const to = goal();
      light = light < 0 || Math.abs(to - light) < 0.5 ? to : light + (to - light) * 0.16;
      show(light);
      frame = light === to ? 0 : requestAnimationFrame(move);
    };
    const wake = () => {
      if (still.matches) show(Number.MAX_SAFE_INTEGER);
      else if (!frame) frame = requestAnimationFrame(move);
    };
    if (still.matches) wake();
    else show((light = goal()));
    addEventListener('scroll', wake, { passive: true });
    addEventListener('resize', wake);
    const forget = onIntro(wake);
    still.addEventListener('change', wake);
    return () => {
      cancelAnimationFrame(frame);
      forget();
      follow.current = undefined;
      removeEventListener('scroll', wake);
      removeEventListener('resize', wake);
      still.removeEventListener('change', wake);
      clear();
    };
  }, [drawn, root, outlets]);

  if (!drawn) return null;
  const { lanes, pins, landings, width, height, start } = drawn;
  return (
    <svg className="au-board-lanes" width={width} height={height} aria-hidden="true">
      <defs>
        <linearGradient id="au-lane-fade" gradientUnits="userSpaceOnUse" x1="0" x2="0" y1={start} y2={start + FADE}>
          <stop stopColor="#000" />
          <stop offset="1" stopColor="#fff" />
        </linearGradient>
        <mask id="au-lane-mask" maskUnits="userSpaceOnUse" x="0" y={start} width={width} height={height}>
          <rect y={start} width={width} height={height} fill="url(#au-lane-fade)" />
        </mask>
      </defs>
      <g ref={group}>
        {lanes.map(({ path, bridge, first, pin }, i) => (
          <g key={i} data-bridge={bridge} mask={first && !pin ? 'url(#au-lane-mask)' : undefined}>
            {!bridge && <path d={path} />}
            <path d={path} data-light="on" strokeDasharray="0 99999" />
            <path d={path} data-light="head" strokeDasharray="0 99999" />
          </g>
        ))}
      </g>
      {pins.map(([x, y], i) => (
        <rect key={i} className="pin" x={x - 3} y={y - 5} width="6" height="10" rx="1" />
      ))}
      {landings.map(([x, y], i) => (
        <circle key={i} cx={x} cy={y} r="2.75" />
      ))}
    </svg>
  );
}
