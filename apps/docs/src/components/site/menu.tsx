import { ArrowRight, ChevronDown } from 'lucide-react';
import { type FocusEvent, type KeyboardEvent, type PointerEvent, useEffect, useRef, useState } from 'react';
import { Link, NavLink } from 'react-router';
import { glide } from './glide';
import { ModuleMark } from '@/components/marks';
import { parts } from '@/data/products';

const groups = [
  { title: 'On the device', names: ['Auris Kernel', 'Auris Drivers', 'Auris Connect'] },
  { title: 'Build and update', names: ['CLI', 'Auris OTA'] },
];

/**
 * Micro OS in the header, with a window of its parts. It opens under a mouse, and with the arrow
 * for a keyboard or a finger. The name itself leads to the page of Micro OS.
 */
export function MicroOsMenu({ as: Tag = 'div' }: { as?: 'div' | 'li' }) {
  const [open, setOpen] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const touched = useRef(false);
  const button = useRef<HTMLButtonElement>(null);
  const window = useRef<HTMLDivElement>(null);
  const change = (next: boolean, delay = 0) => {
    clearTimeout(timer.current);
    if (delay) timer.current = setTimeout(setOpen, delay, next);
    else setOpen(next);
  };
  useEffect(() => () => clearTimeout(timer.current), []);
  useEffect(() => {
    const row = button.current?.closest<HTMLElement>('.au-docs-nav, #nd-nav nav > ul');
    const ends = [
      row && glide(row, ':scope > a, :scope > li > a, .au-menu-tab', '[aria-current], [data-active="true"]'),
      window.current && glide(window.current, 'li a', '[aria-current]'),
    ];
    return () => ends.forEach((end) => end?.());
  }, []);
  const hover = (next: boolean) => (event: PointerEvent) => {
    // A mouse that only passes by opens nothing, and one that cuts a corner closes nothing.
    if (event.pointerType === 'mouse') change(next, next ? 60 : 180);
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== 'Escape' || !open) return;
    change(false);
    button.current?.focus();
  };
  const onBlur = ({ currentTarget, relatedTarget }: FocusEvent) => {
    if (!currentTarget.contains(relatedTarget)) change(false);
  };
  useEffect(() => {
    if (!open) return;
    const outside = ({ target }: globalThis.PointerEvent) => {
      if (!button.current?.closest('.au-menu')?.contains(target as Node)) setOpen(false);
    };
    document.addEventListener('pointerdown', outside);
    return () => document.removeEventListener('pointerdown', outside);
  }, [open]);
  return (
    <Tag
      className="au-menu"
      data-open={open || undefined}
      onPointerEnter={hover(true)}
      onPointerLeave={hover(false)}
      onKeyDown={onKeyDown}
      onBlur={onBlur}
    >
      <div className="au-menu-tab">
        <NavLink
          to="/micro-os"
          onPointerDown={(event) => {
            touched.current = event.pointerType !== 'mouse';
          }}
          onClick={(event) => {
            // The first touch shows the window, which has a link to the page.
            if (touched.current && !open) {
              event.preventDefault();
              change(true);
            } else change(false);
            touched.current = false;
          }}
        >
          Micro OS
        </NavLink>
        <button
          ref={button}
          type="button"
          aria-expanded={open}
          aria-controls="au-menu-window"
          aria-label="Parts of Micro OS"
          onClick={() => change(!open)}
        >
          <ChevronDown aria-hidden="true" />
        </button>
      </div>
      <div id="au-menu-window" className="au-menu-window">
        <div ref={window} className="au-menu-groups">
          {groups.map(({ title, names }) => (
            <section key={title} aria-label={title}>
              <h2>{title}</h2>
              <ul>
                {parts
                  .filter(({ name }) => names.includes(name))
                  .map(({ name, url, menu, ...part }) => (
                    <li key={url}>
                      <NavLink to={url} onClick={() => change(false)}>
                        <span className="au-menu-mark">
                          <ModuleMark name={name} />
                        </span>
                        <span>
                          <strong>
                            {name.replace(/^Auris /, '')}
                            {'chip' in part && <span className="au-chip">{part.chip}</span>}
                          </strong>
                          <small>{menu}</small>
                        </span>
                      </NavLink>
                    </li>
                  ))}
              </ul>
            </section>
          ))}
        </div>
        <Link to="/micro-os" className="au-menu-all" onClick={() => change(false)}>
          Explore Auris Micro OS <ArrowRight aria-hidden="true" />
        </Link>
      </div>
    </Tag>
  );
}
