import { type CSSProperties, type KeyboardEvent, type PointerEvent, type ReactNode, useLayoutEffect, useRef, useState } from 'react';
import { type Card, clamp, type Edge, type Mode, type Rect, resize, type Snap, snapAt } from '../core/wm.ts';
import { useLens } from '../prism/lens.ts';
import type { MenuItem } from '../prism/components.tsx';
import { useContextMenu } from '../prism/context-menu.tsx';
import { ease, leave, play } from '../prism/motion.ts';
import { type WindowWidth, WindowWidthContext } from '../prism/window-width.ts';
import { stageOf, track } from '../prism/track.ts';

interface Props {
  app: string; title: string; mode: Mode; rect: Rect; order: number; focused: boolean;
  snap: Snap | undefined;
  /** Where the window floats when it is not snapped. */
  floating: Rect;
  /** Desktop only: where windows may go. Without it they are fixed. */
  area: Rect | null;
  /** Changes whenever the screen itself changes, so windows then follow it without animating. */
  screen: string;
  /** `away` and `minimised` animate out to the app's icon, `elsewhere` to the side of its workspace. `hidden` leaves at once. All of them stay mounted. */
  state: 'shown' | 'away' | 'minimised' | 'elsewhere' | 'hidden';
  /** For a right click anywhere the app has no menu of its own. */
  items: () => MenuItem[];
  /** Which side its workspace is on: -1 left, 1 right. */
  side: number;
  /** Its place in the overview, while that is open. */
  card: Card | undefined;
  onPlace: (place: { bounds?: Rect; snap?: Snap }) => void; onPreview: (snap: Snap | null) => void;
  onFocus: () => void; onMinimise: () => void; onMaximise: () => void; onClose: () => void; children: ReactNode;
}

/** Drawn for 10 pixels inside a coloured disc. Always visible: nobody should have to point at a button to learn what it does. */
const Glyph = ({ d }: { d: string }) => <svg viewBox="0 0 10 10" width="10" height="10" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={d} /></svg>;
const edges: Edge[] = ['n', 's', 'e', 'w', 'ne', 'nw', 'se', 'sw'];
const same = (a: Rect, b: Rect) => a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height;
/** Pressing these does their own job. Anywhere else along the top of a window moves it. */
const INTERACTIVE = 'button, a, input, select, textarea, label, [role="option"], .window-edge';

/** No title bar: the app runs to every edge and the controls sit on the glass in its top left corner. */
export function WindowFrame(props: Props) {
  const { app, title, mode, rect, order, focused, snap, floating, area, screen, state, items, side, card, onPlace, onPreview, onFocus, onMinimise, onMaximise, onClose, children } = props;
  const frame = useRef<HTMLElement>(null);
  /** Overrides `rect` while the pointer is resizing, or carrying a window out of its slot. The app inside is not rendered again for it. */
  const [live, setLive] = useState<Rect | null>(null);
  /** Counts releases, so a window also settles when it ends up exactly where it began. */
  const [released, setReleased] = useState(0);
  const at = live ?? rect;
  const width: WindowWidth = at.width < 560 ? 'narrow' : at.width < 820 ? 'medium' : 'wide';

  useLens(frame, mode === 'compact' ? null : { bevel: 30, strength: 90 });

  const menu = useContextMenu();
  const before = useRef<{ rect: Rect; state: Props['state']; screen: string; side: number; card?: Card } | null>(null);
  const motion = useRef<Animation | null>(null);
  useLayoutEffect(() => {
    const el = frame.current!;
    const old = before.current;
    before.current = { rect, state, screen, side, card };
    // In the overview the stylesheet moves it. Leaving, it grows back from where its card was.
    if (card || old?.card) {
      motion.current?.cancel();
      if (!card && state === 'shown') {
        const from = old!.card!;
        motion.current = play(el, [{ transformOrigin: '0 0', translate: `${from.x - rect.x}px ${from.y - rect.y}px`, scale: from.scale }, { transformOrigin: '0 0', translate: '0 0', scale: 1 }], 300, ease.move);
      }
      return;
    }
    const home = mode === 'compact';
    const icon = el.closest('.shell')!.querySelector<HTMLElement>(`${home ? '.home' : '.dock'} [data-app='${app}'] .app-icon`);
    if (home) {
      // The stylesheet moves phone apps. They grow from and shrink to their icon.
      if (icon) {
        const stage = stageOf(el), c = stage.centre(icon);
        // The home screen is a little smaller while an app covers it. Where the icon will be once it is back at full size:
        const page = icon.closest<HTMLElement>('.home')!, p = stage.centre(page), k = page.getBoundingClientRect().width / stage.scale / page.offsetWidth;
        c.x = page.offsetLeft + page.offsetWidth / 2 + (c.x - p.x) / k;
        c.y = page.offsetTop + page.offsetHeight / 2 + (c.y - p.y) / k;
        // The point to shrink towards so that the centre of the app lands on the icon. .13 is the scale in prism.css.
        const from = (at: number, size: number) => `${(at - 0.13 * size / 2) / 0.87}px`;
        // On another page than the one in view it is out of sight.
        el.style.transformOrigin = c.x > 0 && c.x < stage.width ? `${from(c.x, stage.width)} ${from(c.y, stage.height)}` : '';
      } else el.style.transformOrigin = ''; // it came from the drawer
      return;
    }
    el.style.transformOrigin = '';
    // Workspaces lie side by side.
    const comes = state === 'shown' && old?.state === 'elsewhere';
    const parts = state === 'elsewhere' && old?.state === 'shown';
    if (comes || parts) {
      motion.current?.cancel();
      const beside: Keyframe = { translate: `${(comes ? old!.side : side) * 100}cqw 0` };
      if (parts) el.style.display = 'block';
      motion.current = play(el, comes ? [beside, { translate: '0 0' }] : [{ translate: '0 0' }, beside], 300, ease.move);
      const done = () => { if (parts) el.style.display = ''; };
      if (motion.current) motion.current.onfinish = motion.current.oncancel = done; else done();
      return;
    }
    const opens = state === 'shown' && (!old || old.state === 'minimised');
    const goes = state === 'minimised' && old?.state === 'shown';
    const settles = state === 'shown' && old?.state === 'shown' && old.screen === screen && !same(old.rect, rect);
    if (opens || goes || settles) motion.current?.cancel();
    if (icon && (opens || goes)) {
      const c = stageOf(el).centre(icon);
      const small: Keyframe = { transform: `translate(${c.x - rect.x - rect.width / 2}px, ${c.y - rect.y - rect.height / 2}px) scale(${64 / rect.width})`, opacity: 0 };
      const full: Keyframe = { transform: 'none', opacity: 1 };
      // It stays in front until it reaches the icon.
      if (goes) { el.style.display = 'block'; el.dataset.leaving = ''; }
      motion.current = opens ? play(el, [small, { opacity: 1, offset: 0.45 }, full], 260) : play(el, [full, { opacity: 1, offset: 0.45 }, small], 220, ease.move);
      const done = () => { if (goes) { el.style.display = ''; delete el.dataset.leaving; } };
      if (motion.current) motion.current.onfinish = motion.current.oncancel = done; else done();
    } else if (settles) {
      // The edges travel and the app inside already has its final size, so it is laid out once and never stretched.
      const box = ({ x, y, width, height }: Rect): Keyframe => ({ left: `${x}px`, top: `${y}px`, width: `${width}px`, height: `${height}px` });
      const final = { width: `${rect.width}px`, height: `${rect.height}px` };
      motion.current = play(el, [box(old.rect), box(rect)], 240, ease.move);
      play(el.querySelector('.window-body')!, [final, final], 240);
    }
  }, [mode, state, screen, rect.x, rect.y, rect.width, rect.height, released, card?.x, card?.y, card?.scale]);
  useLayoutEffect(() => {
    const el = frame.current!;
    return () => {
      const scale = Number(el.style.getPropertyValue('--card-scale')) || 1;
      if (el.dataset.state === 'shown') leave(el, [{ opacity: 1, scale }, { opacity: 0, scale: 0.96 * scale }], 140);
    };
  }, []);

  /** Tells the next animation where the window really is, after the pointer has moved it. */
  const land = (shown: Rect) => {
    before.current = { rect: shown, state: 'shown', screen, side: 0 };
    setLive(null);
    setReleased((n) => n + 1);
  };

  const move = (down: PointerEvent) => {
    const el = frame.current!;
    const target = down.target as Element;
    const stage = stageOf(el);
    const from = stage.point(down);
    if (!area || down.button !== 0 || from.y - rect.y > 56 || target.closest(INTERACTIVE)) return;
    // A snapped window lifts out at its own size, with the pointer over the same part of it.
    const start: Rect = snap ? { ...floating, x: from.x - ((from.x - rect.x) / rect.width) * floating.width, y: rect.y } : rect;
    let moved = false;
    let to: Snap | null = null;
    let now = start;
    track(down.nativeEvent, (e) => {
      const p = stage.point(e);
      if (!moved && Math.hypot(p.x - from.x, p.y - from.y) < 4) return;
      if (!moved) {
        moved = true;
        motion.current?.finish();
        el.dataset.moving = '';
        if (snap) setLive(start);
      }
      now = { ...start, x: start.x + p.x - from.x, y: Math.max(area.y, start.y + p.y - from.y) };
      el.style.translate = `${now.x - start.x}px ${now.y - start.y}px`;
      const next = snapAt(p, stage, area, to);
      if (next !== to) onPreview((to = next));
    }, (_, cancelled) => {
      if (!moved) return;
      delete el.dataset.moving;
      el.style.translate = '';
      onPreview(null);
      land(now);
      if (cancelled) return;
      if (to) onPlace({ bounds: snap ? floating : rect, snap: to });
      else onPlace({ bounds: clamp(now, area) });
    });
  };

  /** With the window itself focused, arrow keys move it, and resize it with Shift. */
  const onKeyDown = (e: KeyboardEvent) => {
    const step = ({ ArrowLeft: [-16, 0], ArrowRight: [16, 0], ArrowUp: [0, -16], ArrowDown: [0, 16] } as Record<string, [number, number]>)[e.key];
    if (!step || !area || e.target !== frame.current) return;
    e.preventDefault();
    const now = snap ? floating : rect;
    onPlace({ bounds: e.shiftKey ? resize(now, 'se', ...step, area) : clamp({ ...now, x: now.x + step[0], y: now.y + step[1] }, area) });
  };

  const pull = (edge: Edge) => (down: PointerEvent) => {
    if (!area || down.button !== 0) return;
    down.stopPropagation();
    onFocus();
    const stage = stageOf(frame.current!);
    const from = stage.point(down);
    let now = rect;
    track(down.nativeEvent, (e) => {
      const p = stage.point(e);
      // A window still gliding into place would ignore the pointer until it arrived.
      if (now === rect) for (const a of [motion.current, ...frame.current!.querySelector('.window-body')!.getAnimations()]) a?.finish();
      now = resize(rect, edge, p.x - from.x, p.y - from.y, area);
      setLive(now);
    }, (_, cancelled) => {
      land(now);
      if (!cancelled && !same(now, rect)) onPlace({ bounds: now });
    });
  };

  return (
    <section
      ref={frame} className="window" data-app={app} data-card={card ? '' : undefined} aria-label={title} tabIndex={-1} data-focused={focused || undefined} data-state={state} data-snap={snap} data-live={live ? '' : undefined}
      style={{ left: at.x, top: at.y, width: at.width, height: at.height, zIndex: order, ...(card && { '--card-x': `${card.x - at.x}px`, '--card-y': `${card.y - at.y}px`, '--card-scale': card.scale }) } as CSSProperties}
      onContextMenu={menu(title, items)} onPointerDownCapture={onFocus} onFocusCapture={onFocus} onPointerDown={move} onKeyDown={onKeyDown}
      aria-description={area ? 'Arrow keys move this window. Hold Shift to resize it.' : undefined}
      onDoubleClick={(e) => { if (area && stageOf(frame.current!).point(e).y - rect.y <= 56 && !(e.target as Element).closest(INTERACTIVE)) onMaximise(); }}
    >
      <h1 className="unseen">{title}</h1>
      <WindowWidthContext value={width}><div className="window-body" data-width={width}>{children}</div></WindowWidthContext>
      {mode !== 'compact' && (
        <div className="window-controls" role="group" aria-label="Window">
          <button type="button" className="close" aria-label={`Close ${title}`} title="Close" onClick={onClose}><i><Glyph d="m2.700 2.700 4.600 4.600M7.300 2.700 2.700 7.300" /></i></button>
          <button type="button" className="minimise" aria-label={`Minimise ${title}`} title="Minimise" onClick={onMinimise}><i><Glyph d="M2.300 5h5.400" /></i></button>
          {mode === 'expanded' && (
            <button type="button" className="maximise" aria-label={`${snap === 'full' ? 'Restore' : 'Maximise'} ${title}`} title={snap === 'full' ? 'Restore' : 'Maximise'} onClick={onMaximise}>
              <i><Glyph d={snap === 'full' ? 'M4 2.300h3.700V6M2.300 4.200h3.500v3.500H2.300Z' : 'M3.300 2.500h3.400a.8.8 0 0 1 .8.8v3.400a.8.8 0 0 1-.8.8H3.300a.8.8 0 0 1-.8-.8V3.300a.8.8 0 0 1 .8-.8Z'} /></i>
            </button>
          )}
        </div>
      )}
      {area && snap !== 'full' && edges.map((edge) => <div key={edge} className="window-edge" data-edge={edge} onPointerDown={pull(edge)} />)}
    </section>
  );
}
