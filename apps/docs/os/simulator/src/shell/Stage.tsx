import { type CSSProperties, type ReactNode, useLayoutEffect, useRef, useState } from 'react';
import { devices, type Insets, type Mode, modeFor, type Size } from '../core/wm.ts';

interface Props {
  requested: 'auto' | Mode;
  style: CSSProperties;
  data: Record<`data-${string}`, string | undefined>;
  onRoots: (roots: { root: HTMLElement | null; below: HTMLElement | null }) => void;
  children: (stage: { mode: Mode; size: Size; safe: Insets; /** Height of the soft keyboard. The mode does not follow it. */ keyboard: number }) => ReactNode;
}

/** Room above a framed screen for the demo button. */
const TOP = 50;
const none: Insets = { top: 0, right: 0, bottom: 0, left: 0 };

/** The simulated screen. It owns logical size and scale; everything inside lays out in stage pixels. */
export function Stage({ requested, style, data, onRoots, children }: Props) {
  const area = useRef<HTMLDivElement>(null);
  const below = useRef<HTMLDivElement>(null);
  const overlay = useRef<HTMLDivElement>(null);
  const tapped = useRef(0);
  const [keyboard, setKeyboard] = useState(0);
  const [space, setSpace] = useState<Size & { safe: Insets } | null>(null);

  useLayoutEffect(() => {
    const el = area.current!;
    const measure = () => {
      // The stylesheet puts the device's safe areas in this padding, the only way for a script to read them.
      const { paddingTop, paddingRight, paddingBottom, paddingLeft } = getComputedStyle(el);
      setSpace({ width: el.clientWidth, height: el.clientHeight, safe: { top: parseFloat(paddingTop), right: parseFloat(paddingRight), bottom: parseFloat(paddingBottom), left: parseFloat(paddingLeft) } });
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    // A soft keyboard covers the page and does not resize it.
    const view = window.visualViewport;
    const onDown = (e: PointerEvent) => { tapped.current = e.clientY; };
    const onKeyboard = () => {
      const covered = view && view.scale === 1 ? el.clientHeight - view.height : 0;
      setKeyboard(covered > 120 ? covered : 0);
    };
    addEventListener('pointerdown', onDown, true);
    view?.addEventListener('resize', onKeyboard);
    return () => { observer.disconnect(); removeEventListener('pointerdown', onDown, true); view?.removeEventListener('resize', onKeyboard); };
  }, []);
  // Runs once the windows have shrunk above the keyboard.
  useLayoutEffect(() => {
    const field = document.activeElement?.closest<HTMLTextAreaElement>('.window textarea');
    if (!keyboard) return;
    const frame = requestAnimationFrame(() => {
      // Safari slides the whole page up to show the field, which is no longer needed.
      scrollTo(0, 0);
      if (!field) return;
      // The caret stays in view: at the end, or in the line that was tapped.
      const hidden = tapped.current - field.getBoundingClientRect().bottom + 48;
      if (field.selectionStart === field.value.length) field.scrollTop = field.scrollHeight;
      else if (hidden > 0) field.scrollTop += hidden;
    });
    return () => cancelAnimationFrame(frame);
  }, [keyboard]);
  useLayoutEffect(() => onRoots({ root: overlay.current, below: below.current }), []);

  const size: Size = requested === 'auto' ? (space ?? { width: 0, height: 0 }) : devices[requested];
  const scale = requested === 'auto' || !space ? 1 : Math.min(1, (space.width - 40) / size.width, (space.height - TOP - 20) / size.height);
  const mode = modeFor(size);

  return (
    <div className="stage-area" ref={area} style={{ ...style, '--keyboard': `${keyboard}px` } as CSSProperties} {...data}>
      <div
        className="stage" data-mode={mode} data-framed={requested === 'auto' ? undefined : ''}
        style={{ width: size.width, height: size.height, ...(requested !== 'auto' && { left: '50%', top: `calc(50% + ${(TOP - 20) / 2}px)`, transform: `translate(-50%, -50%) scale(${scale})` }) }}
      >
        <div className="stage-shell" ref={below}>{space && children({ mode, size, safe: requested === 'auto' ? space.safe : none, keyboard: requested === 'auto' ? keyboard : 0 })}</div>
        <div className="stage-overlays" ref={overlay} />
      </div>
      {scale < 1 && <p className="stage-scale">Shown at {Math.round(scale * 100)}% to fit</p>}
    </div>
  );
}
