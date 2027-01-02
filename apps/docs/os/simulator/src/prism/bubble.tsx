import { type PointerEvent, type RefObject, useLayoutEffect, useRef } from 'react';
import { ease, moves, play, settle } from './motion.ts';
import { swallowClick, track } from './track.ts';

interface Place { left: number; width: number }

/**
 * The glass marker on the chosen item of a bar. It runs to the next one with its front edge ahead of its back edge, lifted off the bar
 * and bending the labels it passes. It can also be carried along with a finger. Items are the bar's own buttons or labels.
 * Render `bubble` as the bar's last child. `at` is the chosen item, or -1 for none.
 */
export function useBubble(bar: RefObject<HTMLElement | null>, at: number) {
  const marker = useRef<HTMLElement>(null);
  const shown = useRef<Place | null>(null);
  const running = useRef<Animation | null>(null);
  const latest = useRef(at);
  latest.current = at;
  const items = () => [...bar.current!.children].filter((el): el is HTMLElement => el !== marker.current);
  const placeOf = (i: number): Place | null => { const el = items()[i]; return el?.offsetWidth ? { left: el.offsetLeft, width: el.offsetWidth } : null; };
  const put = ({ left, width }: Place) => { const s = marker.current!.style; s.left = `${left}px`; s.width = `${width}px`; };

  /** Goes to the chosen item from wherever it is now. */
  const rest = (animate: boolean) => {
    const el = marker.current!;
    const to = placeOf(latest.current);
    const from = shown.current;
    shown.current = to;
    el.toggleAttribute('data-off', !to);
    if (!to) return;
    // Turned round half way, it starts from where it is seen.
    const seen = running.current ? { left: el.offsetLeft, width: el.offsetWidth } : from;
    running.current?.cancel();
    running.current = null;
    put(to);
    if (!animate || !seen || (Math.abs(seen.left - to.left) < 1 && Math.abs(seen.width - to.width) < 1) || !moves(el)) return;
    const right = to.left > seen.left;
    const frames = Array.from({ length: 25 }, (_, i): Keyframe => {
      const t = i / 24;
      const [front, back] = [settle(t * 1.15), settle(Math.max(0, t * 1.15 - 0.13))];
      const [l, r] = right ? [back, front] : [front, back];
      const left = seen.left + (to.left - seen.left) * l;
      const end = seen.left + seen.width + (to.left + to.width - seen.left - seen.width) * r;
      return { left: `${left}px`, width: `${Math.max(12, end - left)}px`, scale: `1 ${1 + 0.13 * Math.sin(Math.PI * Math.min(1, t * 1.5))}` };
    });
    el.dataset.moving = '';
    const animation = play(el, frames, 460, 'linear');
    running.current = animation;
    const done = () => { if (running.current === animation) { running.current = null; delete el.dataset.moving; } };
    if (animation) animation.onfinish = done; else done();
  };
  useLayoutEffect(() => rest(true), [at]);
  useLayoutEffect(() => {
    const sizes = new ResizeObserver(() => { if (!running.current && !('held' in marker.current!.dataset)) rest(false); });
    sizes.observe(bar.current!);
    return () => sizes.disconnect();
  }, []);

  const onPointerDown = (down: PointerEvent<HTMLElement>) => {
    if (down.button !== 0 || latest.current < 0) return;
    const el = marker.current!;
    const box = bar.current!.getBoundingClientRect();
    const scale = box.width / bar.current!.offsetWidth || 1;
    let over = -1;
    const nearest = (x: number) => items().reduce((best, item, i, all) => (Math.abs(item.offsetLeft + item.offsetWidth / 2 - x) < Math.abs(all[best]!.offsetLeft + all[best]!.offsetWidth / 2 - x) ? i : best), 0);
    track(down.nativeEvent, (e) => {
      if (over < 0 && Math.abs(e.clientX - down.clientX) / scale < 8) return;
      running.current?.cancel();
      running.current = null;
      el.dataset.held = el.dataset.moving = '';
      const x = (e.clientX - box.left) / scale;
      over = nearest(x);
      const width = items()[over]!.offsetWidth;
      const all = items();
      const last = all.at(-1)!;
      put(shown.current = { left: Math.max(all[0]!.offsetLeft, Math.min(last.offsetLeft + last.offsetWidth - width, x - width / 2)), width });
    }, (_, cancelled) => {
      if (over < 0) return;
      delete el.dataset.held;
      delete el.dataset.moving;
      const item = items()[over];
      if (!cancelled && over !== latest.current) (item?.querySelector('input') ?? item)?.click();
      swallowClick();
      // After React has taken the choice, or to go back where nothing was chosen.
      requestAnimationFrame(() => { if (marker.current && !running.current) rest(true); });
    });
  };
  return { bubble: <i ref={marker} className="bubble" aria-hidden="true" />, onPointerDown };
}

/** Lets a menu grow out of its glass button and shrink back into it. `button` is the button's box relative to the menu. */
export function morph(menu: HTMLElement, button: { x: number; y: number; width: number; height: number }) {
  const [sx, sy] = [button.width / menu.offsetWidth, button.height / menu.offsetHeight];
  const round = Math.min(button.width, button.height) / 2;
  const radius = getComputedStyle(menu).borderTopLeftRadius;
  const small: Keyframe = { transformOrigin: '0 0', translate: `${button.x}px ${button.y}px`, scale: `${sx} ${sy}`, borderRadius: `${round / sx}px / ${round / sy}px` };
  const full: Keyframe = { transformOrigin: '0 0', translate: '0 0', scale: '1 1', borderRadius: radius };
  play(menu, [small, full], 420, ease.spring);
  return [{ ...full, opacity: 1 }, { ...small, opacity: 1, offset: 0.85 }, { ...small, opacity: 0 }];
}
