/*
 * While the mouse moves over `area`, the figures in `drawing` slow down to a stop and watch it. When it
 * rests, they go back to where they were in their round, and carry on. Every value is on a spring, and
 * all of them move in one loop, so a new place of the mouse only changes where they are going.
 */

type Spring = { at: number; speed: number; to: number };
const spring = (at: number): Spring => ({ at, speed: 0, to: at });

/** One step of a spring that never swings past its goal. `pace` is how fast it gets there. */
export function step(spring: Spring, pace: number, seconds: number) {
  const away = spring.at - spring.to;
  const push = (spring.speed + pace * away) * seconds;
  const fade = Math.exp(-pace * seconds);
  spring.at = spring.to + (away + push) * fade;
  spring.speed = (spring.speed - pace * push) * fade;
  if (Math.abs(spring.at - spring.to) < 0.001 && Math.abs(spring.speed) < 0.01) {
    spring.at = spring.to;
    spring.speed = 0;
  }
}

const EYE = 15;
const LEAN = 8;
const ROUND = 10;
/** How long the mouse rests before the round goes on, in ms. */
const REST = 700;
/** From the core of the glyph to the middle of its window, and how far the core can go from there. */
const middle = { x: 10.5, y: -13.5 };
const reach = { x: 17, y: 18 };

export function watchMouse(drawing: SVGSVGElement, area: HTMLElement) {
  const still = matchMedia('(prefers-reduced-motion: reduce)');
  const core = drawing.querySelector<SVGElement>('.core');
  const figures = [...drawing.querySelectorAll<SVGGElement>('.watcher')].flatMap((body) => {
    const eye = body.querySelector<SVGGElement>('.eye');
    const shell = body.querySelector('.body, .nano, .lite');
    return eye && shell ? [{ body, eye, shell, x: spring(0), y: spring(0), open: spring(1), turn: spring(0), stretch: spring(1), from: { x: 0, y: 0, size: 1 } }] : [];
  });
  /** The speed of the round: 1 as usual, 0 while it waits. */
  const round = spring(1);
  let mouse = { x: 0, y: 0 };
  let watching = false;
  let moved = 0;
  let last = 0;
  let frame = 0;

  const rounds = () => drawing.getAnimations({ subtree: true });
  const time = () => drawing.querySelector('.whole')?.getAnimations()[0]?.currentTime ?? 0;
  /** Where the round has the eye of Auris right now. */
  const pose = () => {
    if (!core) return { x: 0, y: 0, open: 1 };
    for (const look of core.getAnimations()) look.currentTime = time();
    const { transform } = getComputedStyle(core);
    const { d, e, f } = new DOMMatrix(transform === 'none' ? '' : transform);
    return { x: e, y: f, open: d };
  };
  /** Either the round moves the eye, or the mouse does. */
  const hand = (toMouse: boolean) => {
    if (core) core.style.animation = toMouse ? 'none' : '';
  };

  const show = ({ body, eye, x, y, open, turn, stretch }: (typeof figures)[number]) => {
    eye.style.transform = `translate(${x.at}px, ${y.at}px) scaleY(${open.at})`;
    body.style.transform = `rotate(${turn.at}deg) scaleY(${stretch.at})`;
  };

  const start = () => {
    const now = pose();
    hand(true);
    const { left, top } = drawing.getBoundingClientRect();
    for (const [i, figure] of figures.entries()) {
      const box = figure.shell.getBoundingClientRect();
      // Measured once, so that leaning does not change where a figure looks.
      figure.from = { x: box.left + box.width / 2 - left, y: box.top + box.height / 2 - top, size: box.width };
      if (i === 0) for (const key of ['x', 'y', 'open'] as const) figure[key] = spring(now[key]);
      show(figure);
    }
  };

  const move = (now: number) => {
    const seconds = Math.min(now - last, 50) / 1000;
    last = now;
    const rests = now - moved > REST;
    const { left, top } = drawing.getBoundingClientRect();
    if (rests && watching && round.at === 0) {
      // The round stands still by now, so this is the place to bring the eye back to.
      hand(false);
      const back = pose();
      hand(true);
      for (const [i, figure] of figures.entries()) {
        figure.x.to = i ? 0 : back.x;
        figure.y.to = i ? 0 : back.y;
        figure.open.to = i ? 1 : back.open;
        figure.turn.to = 0;
        figure.stretch.to = 1;
      }
    } else if (watching) {
      for (const figure of figures) {
        const [x, y] = [mouse.x - left - figure.from.x, mouse.y - top - figure.from.y];
        // The eye goes all the way to the side once the mouse is outside the figure.
        const far = Math.max(Math.hypot(x, y), figure.from.size / 2);
        figure.x.to = middle.x + (x / far) * reach.x;
        figure.y.to = middle.y + (y / far) * reach.y;
        figure.open.to = 1;
        figure.turn.to = (x / far) * 5;
        figure.stretch.to = 1 - (y / far) * 0.04;
      }
    }
    round.to = watching ? 0 : 1;
    step(round, ROUND, seconds);
    let busy = round.at !== round.to;
    for (const figure of watching ? figures : []) {
      const { x, y, open, turn, stretch } = figure;
      for (const value of [x, y, open]) step(value, EYE, seconds);
      for (const value of [turn, stretch]) step(value, LEAN, seconds);
      busy ||= [x, y, open, turn, stretch].some((value) => value.at !== value.to);
      show(figure);
    }
    if (watching && rests && !busy) {
      watching = false;
      hand(false);
      pose();
      for (const { body, eye } of figures) body.style.transform = eye.style.transform = '';
      busy = true;
    }
    for (const animation of rounds()) animation.playbackRate = round.at;
    frame = busy || watching ? requestAnimationFrame(move) : 0;
  };

  const notice = ({ pointerType, clientX: x, clientY: y }: PointerEvent) => {
    // A browser also sends this when the page moves below a mouse that rests.
    if (pointerType === 'touch' || still.matches || (x === mouse.x && y === mouse.y)) return;
    mouse = { x, y };
    moved = performance.now();
    if (!watching) start();
    watching = true;
    if (frame) return;
    last = moved;
    frame = requestAnimationFrame(move);
  };
  area.addEventListener('pointermove', notice);
  return () => {
    area.removeEventListener('pointermove', notice);
    cancelAnimationFrame(frame);
  };
}
