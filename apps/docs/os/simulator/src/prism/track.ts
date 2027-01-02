/**
 * Follows one pointer from press to release, wherever it goes. Listening on the window catches
 * fast mouse moves that leave the element at once, without the retargeted clicks of pointer capture.
 * Escape, and the browser taking the pointer away, end it as cancelled. A second finger, and Ctrl with a click, start nothing.
 */
export function track(start: PointerEvent, move: (e: PointerEvent) => void, end: (last: PointerEvent, cancelled: boolean) => void) {
  if (!start.isPrimary || start.ctrlKey) return;
  const done = new AbortController();
  const { signal } = done;
  let last = start;
  const finish = (cancelled: boolean) => { done.abort(); end(last, cancelled); };
  const mine = (run: () => void) => (e: PointerEvent) => { if (e.pointerId === start.pointerId) { last = e; run(); } };
  addEventListener('pointermove', mine(() => {
    // A system menu can swallow the release.
    if (last.pointerType === 'mouse' && !last.buttons) finish(true); else move(last);
  }), { signal });
  addEventListener('pointerup', mine(() => finish(false)), { signal });
  addEventListener('pointercancel', mine(() => finish(true)), { signal });
  addEventListener('keydown', (e: KeyboardEvent) => { if (e.key !== 'Escape') return;
    e.stopPropagation();
    finish(true);
    // The button is still down. Its release must not press whatever is under it.
    const after = new AbortController();
    const late = { signal: after.signal, capture: true };
    addEventListener('pointerup', (up: PointerEvent) => { after.abort(); if (up.pointerId === start.pointerId) swallowClick(); }, late);
    for (const name of ['pointerdown', 'pointercancel']) addEventListener(name, () => after.abort(), late);
  }, { signal, capture: true });
}

/** Drops the click that the browser sends right after a drag. After a touch it can come `within` some time. */
export function swallowClick(within = 0) {
  const swallow = (e: Event) => { e.stopPropagation(); e.preventDefault(); };
  addEventListener('click', swallow, { capture: true, once: true });
  setTimeout(() => removeEventListener('click', swallow, { capture: true }), within);
}

type At = { clientX: number; clientY: number };
/** Converts browser positions to stage pixels, whatever the simulated screen is scaled to. */
export function stageOf(el: Element) {
  const stage = el.closest<HTMLElement>('.stage')!;
  const r = stage.getBoundingClientRect();
  const scale = r.width / stage.offsetWidth || 1;
  return {
    scale, width: stage.offsetWidth, height: stage.offsetHeight,
    point: (e: At) => ({ x: (e.clientX - r.left) / scale, y: (e.clientY - r.top) / scale }),
    centre(target: Element) {
      const t = target.getBoundingClientRect();
      return { x: (t.left + t.width / 2 - r.left) / scale, y: (t.top + t.height / 2 - r.top) / scale };
    },
  };
}
