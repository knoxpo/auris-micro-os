import { Clipboard, Copy, Scissors, TextSelect, Undo2 } from 'lucide-react';
import { createContext, type MouseEvent, type ReactNode, use, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { Menu, type MenuItem, OverlayContext } from './components.tsx';
import { stageOf, swallowClick } from './track.ts';

type Open = (e: MouseEvent, label: string, items: MenuItem[]) => void;
const ContextMenuContext = createContext<Open>(() => {});

type Field = HTMLInputElement | HTMLTextAreaElement;
const fieldAt = (target: EventTarget) => (target as Element).closest<Field>('textarea, input:not([type=checkbox], [type=radio], [type=range])');

/** Selected text under the pointer, outside text fields. */
const textAt = (target: EventTarget) => { const s = getSelection(); return s && !s.isCollapsed && s.containsNode(target as Node, true) ? s.toString() : ''; };

/** For now: execCommand is deprecated, but it is the only way that keeps the field's own undo history. Paste asks the browser for permission. */
const textItems = (field: Field): MenuItem[] => {
  const [from, to] = [field.selectionStart ?? 0, field.selectionEnd ?? 0];
  const run = (command: string, text?: string) => { field.focus(); field.setSelectionRange(from, to); document.execCommand(command, false, text); };
  const some = from !== to;
  return [
    { label: 'Undo', icon: <Undo2 size={15} />, run: () => run('undo') }, 'separator',
    { label: 'Cut', icon: <Scissors size={15} />, disabled: !some || field.readOnly, run: () => run('cut') },
    { label: 'Copy', icon: <Copy size={15} />, disabled: !some, run: () => run('copy') },
    { label: 'Paste', icon: <Clipboard size={15} />, disabled: field.readOnly || !navigator.clipboard?.readText, run: () => { navigator.clipboard.readText().then((text) => run('insertText', text), () => { /* The person said no to the browser. */ }); } },
    { label: 'Select all', icon: <TextSelect size={15} />, disabled: !field.value, run: () => { field.focus(); field.select(); } },
  ];
};

const HOLD = 480;
/**
 * The browser's own menu never opens. A right click, a click with Ctrl, the menu key, or holding a finger still opens one of ours instead:
 * that of the nearest thing with `useContextMenu`, or the one for text inside a text field.
 */
export function ContextMenus({ children }: { children: ReactNode }) {
  const { root } = use(OverlayContext);
  const [menu, setMenu] = useState<{ at: { left: number; top: number }; label: string; items: MenuItem[]; from: Element | null; id: number } | null>(null);
  const opened = useRef(0);
  const open: Open = (e, label, items) => {
    if (!root || !items.length) return;
    // From the keyboard there is no position, so it opens on the thing itself.
    const keyed = (e.nativeEvent as PointerEvent).pointerType === '';
    const box = keyed && ((e.target as Element).querySelector('[aria-selected=true]') ?? (e.target as Element)).getBoundingClientRect();
    const { x, y } = stageOf(root).point(box ? { clientX: box.left + 16, clientY: box.top + box.height / 2 } : e);
    opened.current++;
    setMenu({ at: { left: x, top: y }, label, items, from: document.activeElement, id: opened.current });
  };

  useEffect(() => {
    const block = (e: Event) => e.preventDefault();
    // Safari on a phone sends no event for a long press, so this makes one. Where the browser sends its own, that one comes first and this stops.
    let stop = () => {};
    const press = (down: PointerEvent) => {
      stop();
      // Holding a widget still is how it is picked up while editing.
      if (down.pointerType !== 'touch' || !down.isPrimary || (down.target as Element).closest('[data-editing]')) return;
      const done = new AbortController();
      const { signal } = done;
      const timer = setTimeout(() => {
        const before = opened.current;
        done.abort();
        down.target!.dispatchEvent(new window.MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: down.clientX, clientY: down.clientY }));
        // Lifting the finger must not also press what is under it.
        if (opened.current === before) return;
        // Nor go on dragging what it was holding.
        dispatchEvent(new window.PointerEvent('pointercancel', { pointerId: down.pointerId }));
        const held = new AbortController();
        const until = { signal: held.signal, capture: true };
        addEventListener('pointerup', () => { held.abort(); swallowClick(80); }, until);
        // The browser's own event for the same press comes second, and would land on the menu.
        addEventListener('contextmenu', (e) => { e.preventDefault(); e.stopPropagation(); }, until);
        for (const name of ['pointercancel', 'pointerdown']) addEventListener(name, () => held.abort(), until);
      }, HOLD);
      stop = () => { clearTimeout(timer); done.abort(); };
      addEventListener('pointermove', (e: PointerEvent) => { if (Math.hypot(e.clientX - down.clientX, e.clientY - down.clientY) > 8) stop(); }, { signal });
      for (const name of ['pointerup', 'pointercancel', 'contextmenu', 'scroll']) addEventListener(name, () => stop(), { signal, capture: true });
    };
    document.addEventListener('contextmenu', block);
    document.addEventListener('pointerdown', press, true);
    return () => { stop(); document.removeEventListener('contextmenu', block); document.removeEventListener('pointerdown', press, true); };
  }, []);

  return (
    <ContextMenuContext value={open}>
      <div
        className="menus-from" onContextMenu={(e) => {
          const field = fieldAt(e.target);
          const selected = textAt(e.target);
          if (field) open(e, 'Text', textItems(field));
          else if (selected) open(e, 'Text', [{ label: 'Copy', icon: <Copy size={15} />, disabled: !navigator.clipboard, run: () => { void navigator.clipboard.writeText(selected); } }]);
        }}
      >
        {children}
      </div>
      {menu && root && createPortal(<Menu key={menu.id} label={menu.label} at={menu.at} trigger={null} items={menu.items} close={(refocus) => { setMenu(null); if (refocus && menu.from instanceof HTMLElement) menu.from.focus({ preventScroll: true }); }} />, root)}
    </ContextMenuContext>
  );
}

/** `onContextMenu={menu('Name', () => items)}`. Text fields and selected text inside keep the menu for text. */
export function useContextMenu() {
  const open = use(ContextMenuContext);
  return (label: string, items: () => MenuItem[]) => (e: MouseEvent) => {
    if (fieldAt(e.target) || textAt(e.target)) return;
    e.stopPropagation();
    e.preventDefault();
    open(e, label, items());
  };
}

/** Copies a short text. Only on secure pages, where the browser allows it. */
export const copyItem = (label: string, text: string): MenuItem => ({ label, icon: <Copy size={15} />, disabled: !navigator.clipboard, run: () => { void navigator.clipboard.writeText(text); } });
