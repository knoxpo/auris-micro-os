import { X } from 'lucide-react';
import {
  type ButtonHTMLAttributes, createContext, type CSSProperties, type HTMLAttributes, type InputHTMLAttributes, type KeyboardEvent, type ReactNode, type RefObject, type UIEvent,
  use, useEffect, useId, useLayoutEffect, useRef, useState,
} from 'react';
import { createPortal } from 'react-dom';
import { useLens } from './lens.ts';
import { leave } from './motion.ts';
import { morph, useBubble } from './bubble.tsx';

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: 'primary' | 'secondary' | 'subtle' | 'danger';
  busy?: boolean;
};
export function Button({ variant = 'secondary', busy, className = '', children, ...rest }: ButtonProps) {
  return (
    <button type="button" {...rest} className={`button ${variant} ${className}`} aria-busy={busy || undefined} disabled={busy || rest.disabled}>
      {children}
    </button>
  );
}
/** A piece of glass that floats over scrolling content and holds the controls of an app. On a desktop it is only a box. */
export function Glass({ as: Tag = 'div', box: given, className = '', children, ...rest }: HTMLAttributes<HTMLElement> & { as?: 'div' | 'nav'; box?: RefObject<HTMLElement | null> }) {
  const own = useRef<HTMLElement>(null);
  const box = given ?? own;
  useLens(box, { bevel: 14, strength: 36 });
  return <Tag {...rest} ref={box as RefObject<HTMLDivElement | null>} className={`glass ${className}`}>{children}</Tag>;
}
/** For the scrolling part under floating glass: lets the bar show a small title once the large one has gone. */
export const onScrolled = (e: UIEvent<HTMLElement>) => { e.currentTarget.parentElement!.toggleAttribute('data-scrolled', e.currentTarget.scrollTop > 36); };

/** Icon-only button. `label` is both the accessible name and the tooltip. */
export function IconButton({ label, className = '', ...rest }: ButtonHTMLAttributes<HTMLButtonElement> & { label: string }) {
  return <button type="button" title={label} aria-label={label} {...rest} className={`icon-button ${className}`} />;
}

export function Switch({ checked, onChange, ...rest }: { checked: boolean; onChange: (on: boolean) => void } & Omit<InputHTMLAttributes<HTMLInputElement>, 'onChange'>) {
  return <input {...rest} type="checkbox" role="switch" className="switch" checked={checked} onChange={(e) => onChange(e.target.checked)} />;
}

export function Slider({ value, onChange, unit = '', ...rest }: { value: number; onChange: (v: number) => void; unit?: string } & Omit<InputHTMLAttributes<HTMLInputElement>, 'onChange' | 'value'>) {
  return (
    <span className="slider" style={{ '--fill': `${value}%` } as CSSProperties}>
      <input min={0} max={100} {...rest} type="range" value={value} onChange={(e) => onChange(e.target.valueAsNumber)} />
      <output>{value}{unit}</output>
    </span>
  );
}

/** Native radios, so arrow keys and form semantics come from the browser. */
export function Segmented<T extends string>({ label, value, options, onChange, ...ids }: {
  label?: string; value: T; options: readonly (readonly [T, ReactNode])[]; onChange: (v: T) => void; 'aria-labelledby'?: string; 'aria-describedby'?: string;
}) {
  const name = useId();
  const box = useRef<HTMLDivElement>(null);
  const { bubble, onPointerDown } = useBubble(box, options.findIndex(([option]) => option === value));
  return (
    <div ref={box} className="segmented" role="radiogroup" onPointerDown={onPointerDown} aria-label={label} {...ids}>
      {options.map(([option, text]) => (
        <label key={option}>
          <input type="radio" name={name} checked={option === value} onChange={() => onChange(option)} />
          <span>{text}</span>
        </label>
      ))}
      {bubble}
    </div>
  );
}

export function TextField({ label, hint, error, ...rest }: InputHTMLAttributes<HTMLInputElement> & { label: string; hint?: string; error?: string }) {
  const id = useId();
  const note = error ?? hint;
  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      <input {...rest} id={id} aria-invalid={error ? true : undefined} aria-describedby={note ? `${id}-note` : undefined} />
      {note && <p id={`${id}-note`} className={error ? 'error' : 'hint'}>{note}</p>}
    </div>
  );
}

export function Progress({ label, value }: { label: string; value?: number }) {
  return (
    <div className="progress">
      <span>{label}</span>
      <span className="secondary">{value === undefined ? 'Working' : `${Math.round(value * 100)}%`}</span>
      <progress aria-label={label} value={value} />
    </div>
  );
}

/** Where menus and dialogs render: inside the stage, above the shell. `below` becomes inert under a dialog. */
export const OverlayContext = createContext<{ root: HTMLElement | null; below: HTMLElement | null }>({ root: null, below: null });

/** Closes something non-modal: a press outside it, or Escape. `close(true)` also returns focus. */
export function useDismiss(box: RefObject<HTMLElement | null>, trigger: () => HTMLElement | null, close: (refocus: boolean) => void) {
  const latest = useRef(close);
  latest.current = close;
  useEffect(() => {
    // The trigger toggles by itself.
    // A right-click menu may open from a panel, and is the first to close.
    const other = (menu: Element | null) => !!menu && menu !== box.current;
    // The system buttons of a phone close it by themselves: Back must do nothing more than that.
    // So does the bar, for the search and the drawer: a swipe up from it leaves them.
    const outside = (e: PointerEvent) => !(e.target as Element).closest(box.current?.matches('.launcher') ? '.nav-buttons, .home-bar' : '.nav-buttons') && !other((e.target as Element).closest('.menu')) && !box.current?.contains(e.target as Node) && !trigger()?.contains(e.target as Node) && latest.current(false);
    const onKey = (e: globalThis.KeyboardEvent) => e.key === 'Escape' && !other(document.querySelector('.menu:not([data-ghost])')) && latest.current(true);
    document.addEventListener('pointerdown', outside, true);
    document.addEventListener('keydown', onKey);
    return () => { document.removeEventListener('pointerdown', outside, true); document.removeEventListener('keydown', onKey); };
  }, []);
}

function useReturnFocus() {
  const origin = useRef<Element | null>(null);
  // Captured before anything in the overlay takes focus.
  if (origin.current === null && typeof document !== 'undefined') origin.current = document.activeElement;
  useEffect(() => () => {
    const target = origin.current;
    // After the overlay unmounts and the layer below stops being inert.
    queueMicrotask(() => target instanceof HTMLElement && target.isConnected && target.focus());
  }, []);
}

/** The second half of a double click belongs to what was there before, not to a button that has just appeared under it. */
export const onlyFirst = (e: Pick<MouseEvent, 'detail' | 'stopPropagation' | 'preventDefault'>) => { if (e.detail > 1) { e.stopPropagation(); e.preventDefault(); } };

export function Dialog({ title, description, actions, onDismiss, children }: {
  title: string; description?: string; actions: ReactNode; onDismiss: () => void; children?: ReactNode;
}) {
  const { root, below } = use(OverlayContext);
  const box = useRef<HTMLDivElement>(null);
  const id = useId();
  useReturnFocus();
  useLayoutEffect(() => {
    const scrim = box.current?.parentElement;
    return () => { if (scrim) leave(scrim, [{ opacity: 1 }, { opacity: 0 }], 120); };
  }, []);
  useLayoutEffect(() => {
    if (!below) return;
    const depth = Number(below.dataset.modals ?? 0) + 1;
    below.dataset.modals = String(depth);
    below.inert = true;
    box.current?.querySelector<HTMLElement>('[autofocus], input, button')?.focus();
    return () => {
      const left = Number(below.dataset.modals) - 1;
      below.dataset.modals = String(left);
      below.inert = left > 0;
    };
  }, [below]);
  useEffect(() => {
    // On the document, because focus can be in the host strip or nowhere. Only the top dialog answers.
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.key === 'Escape' && [...document.querySelectorAll('.dialog')].filter((d) => !d.closest('[data-ghost]')).at(-1) === box.current) onDismiss();
    };
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  });
  if (!root) return null;
  // No aria-modal: the simulated system is inert, but the host strip stays reachable on purpose.
  return createPortal(
    // The system buttons of a phone are under this. They only cancel, as Escape does.
    <div className="scrim" onClick={(e) => { const nav = document.querySelector('.nav-buttons')?.getBoundingClientRect(); if (e.target === e.currentTarget && nav && e.clientY >= nav.top) onDismiss(); }}>
      <div
        ref={box} role="dialog" tabIndex={-1} aria-labelledby={`${id}-t`} aria-describedby={description ? `${id}-d` : undefined}
        className="dialog"
      >
        <h2 id={`${id}-t`}>{title}</h2>
        {description && <p id={`${id}-d`}>{description}</p>}
        {children}
        <div className="dialog-actions" onClickCapture={onlyFirst}>{actions}</div>
      </div>
    </div>,
    root,
  );
}

export type MenuItem = { label: string; icon?: ReactNode; shortcut?: string; danger?: boolean; disabled?: boolean; checked?: boolean; run: () => void } | 'separator';

/** In stage pixels. */
interface MenuPlace { left: number; top: number; /** Where it ends instead if there is no room below. */ above?: number; /** The glass button it grows out of. */ glass?: { left: number; top: number; width: number; height: number } }

/** A button that opens a menu. Arrow keys, Home, End, type-ahead and Escape follow the ARIA menu pattern. */
export function MenuButton({ label, items, children, className = 'button subtle' }: { label: string; items: MenuItem[] | (() => MenuItem[]); children: ReactNode; className?: string }) {
  const { root } = use(OverlayContext);
  const button = useRef<HTMLButtonElement>(null);
  const [at, setAt] = useState<MenuPlace | null>(null);
  const open = () => {
    if (!root || !button.current) return;
    // Floating glass turns into its menu: the whole pill, or in a tab bar only the tab. Other buttons keep theirs below them.
    const glass = button.current.closest('.stage:not([data-mode=expanded]) .glass');
    const [b, r] = [(glass && !glass.matches('.tab-bar') ? glass : button.current).getBoundingClientRect(), root.getBoundingClientRect()];
    // The stage may be scaled; menu positions are in stage pixels.
    const scale = r.width / root.offsetWidth || 1;
    const [left, top, bottom] = [(b.left - r.left) / scale, (b.top - r.top) / scale, (b.bottom - r.top) / scale];
    setAt(glass ? { left, top, above: bottom, glass: { left, top, width: b.width / scale, height: b.height / scale } } : { left, top: bottom + 6, above: top - 6 });
  };
  return (
    <>
      <button ref={button} type="button" className={className} aria-haspopup="menu" aria-expanded={at !== null} aria-label={label} title={typeof children === 'string' ? undefined : label} onClick={() => (at ? setAt(null) : open())}>{children}</button>
      {at && root && createPortal(<Menu label={label} items={typeof items === 'function' ? items() : items} at={at} trigger={button.current} close={(refocus) => { setAt(null); if (refocus) button.current?.focus(); }} />, root)}
    </>
  );
}

/** The menu itself. Use it directly for a context menu. `at` is in stage pixels. */
export function Menu({ label, items, at, trigger, close }: { label: string; items: MenuItem[]; at: MenuPlace; trigger: HTMLElement | null; close: (refocus: boolean) => void }) {
  const list = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState(at);
  const enabled = () => [...list.current!.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')];
  useLayoutEffect(() => {
    const el = list.current!;
    const space = el.offsetParent as HTMLElement;
    // In the right half its right edge stays where the button's was.
    const start = at.glass && at.glass.left + at.glass.width / 2 > space.clientWidth / 2 ? at.glass.left + at.glass.width - el.offsetWidth : at.left;
    const left = Math.max(8, Math.min(start, space.clientWidth - el.offsetWidth - 8));
    const lowest = space.clientHeight - el.offsetHeight - 8;
    const top = Math.max(8, at.top > lowest && at.above ? at.above - el.offsetHeight : Math.min(at.top, lowest));
    setPosition({ left, top });
    el.style.setProperty('--from', `${at.left - left + 14}px ${at.top - top}px`);
    enabled()[0]?.focus({ preventScroll: true });
    const back = at.glass && morph(el, { x: at.glass.left - left, y: at.glass.top - top, width: at.glass.width, height: at.glass.height });
    return () => leave(el, back ?? [{ opacity: 1, translate: '0 0' }, { opacity: 0, translate: '0 -3px' }], back ? 240 : 120);
  }, []);
  useDismiss(list, () => trigger, close);
  useLens(list, { bevel: 14, strength: 30 });
  const onKeyDown = (e: KeyboardEvent) => {
    const all = enabled();
    const now = all.indexOf(document.activeElement as HTMLButtonElement);
    const go = (i: number) => { e.preventDefault(); all[(i + all.length) % all.length]?.focus(); };
    if (e.key === 'ArrowDown') go(now + 1);
    else if (e.key === 'ArrowUp') go(now - 1);
    else if (e.key === 'Home') go(0);
    else if (e.key === 'End') go(all.length - 1);
    else if (e.key === 'Tab') close(true);
    else if (e.key.length === 1) {
      const hit = [...all.slice(now + 1), ...all].find((b) => b.textContent?.toLowerCase().startsWith(e.key.toLowerCase()));
      hit?.focus();
    }
  };
  return (
    <div ref={list} role="menu" aria-label={label} className="menu" data-glass={at.glass ? '' : undefined} style={position} onKeyDown={onKeyDown}>
      {items.map((item, i) =>
        item === 'separator' ? <hr key={`s${i}`} /> : (
          <button
            key={item.label} type="button" disabled={item.disabled} tabIndex={-1} className={item.danger ? 'danger' : ''}
            role={item.checked === undefined ? 'menuitem' : 'menuitemcheckbox'} aria-checked={item.checked}
            onClick={(e) => { e.currentTarget.dataset.picked = ''; close(true); item.run(); }}
          >
            <span className="menu-icon">{item.icon}</span>{item.label}{item.shortcut && <kbd>{item.shortcut}</kbd>}
          </button>
        ))}
    </div>
  );
}

export const CloseIcon = () => <X size={15} strokeWidth={2} />;
