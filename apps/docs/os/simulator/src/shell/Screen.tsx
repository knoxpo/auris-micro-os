import { type ComponentProps, type RefObject, useLayoutEffect, useRef } from 'react';
import { onlyFirst } from '../prism/components.tsx';
import { ease, leave } from '../prism/motion.ts';

const FADE: Keyframe[] = [{ opacity: 1 }, { opacity: 0 }];
/** Like a pane of glass that is pushed up and away. */
const LIFT: Keyframe[] = [{ translate: '0 0', borderRadius: '0', easing: ease.move }, { translate: '0 -104%', borderRadius: '0 0 56px 56px' }];

/** Covers the whole simulated screen. It takes the focus, Enter presses its main button, and an inert copy fades out when it goes, or is lifted away if it has `data-lift`. */
export function Screen({ kind, label, children, ref, onKeyDown, ...rest }: ComponentProps<'section'> & { kind: string; label: string; ref?: RefObject<HTMLElement | null> }) {
  const own = useRef<HTMLElement>(null);
  const box = ref ?? own;
  useLayoutEffect(() => {
    const el = box.current!;
    el.focus({ preventScroll: true });
    return () => { if ('lift' in el.dataset) leave(el, LIFT, 620, 'linear'); else leave(el, FADE, 320); };
  }, []);
  return (
    <section
      ref={box} className={`screen ${kind}`} aria-label={label} tabIndex={-1} onClickCapture={(e) => { if (!(e.target as Element).closest('.lock-keys')) onlyFirst(e); }}
      onKeyDown={(e) => {
        onKeyDown?.(e);
        if (e.defaultPrevented || e.target !== e.currentTarget || (e.key !== 'Enter' && e.key !== ' ')) return;
        e.preventDefault();
        if (!e.repeat) e.currentTarget.querySelector<HTMLElement>('[data-first]')?.click();
      }} {...rest}
    >{children}</section>
  );
}
