import type { AppId } from '../apps/catalog.tsx';
import type { Mode } from '../core/wm.ts';
import type { Host } from '../platform/host.ts';
import { Notices } from '../platform/notices.ts';
import { DEMO_CODE } from '../platform/people.ts';
import type { Preferences } from '../prism/tokens.ts';
import { Settings } from '../platform/settings.ts';
import { Spaces } from '../platform/spaces.ts';
import { ease, moves } from '../prism/motion.ts';
import { Desk } from './desk.ts';
import { Session } from './session.ts';

/*
 * Guided tours for a page that shows the simulation in a frame. A drawn pointer presses, drags and
 * types in the real interface, so a tour can only show what a person can do too.
 *
 * In:  { auris: 'play', tour }, { auris: 'stop' }
 * Out: { auris: 'ready' }, { auris: 'step', tour, text }, { auris: 'end', tour, done }
 */

/** Ends a tour from inside, whether it was stopped or something it needs is not there. */
class Stopped extends Error {}

type Point = { x: number; y: number };
const ARROW = '<svg width="30" height="34" viewBox="0 0 30 34"><path d="M5 3.500v22.600l6-5.700 4 9.300 4.300-1.900-4-9 8.200-.6z" fill="#14181d" stroke="#fff" stroke-width="2" stroke-linejoin="round"/></svg>';

export function tours(host: Host) {
  const tell = (message: object) => parent.postMessage(message, '*'); // nothing in it is private
  const settings = host.root.get(Settings);
  const spaces = host.root.get(Spaces);
  let playing: { tour: string; stop: AbortController } | null = null;
  let at: Point = { x: innerWidth * 0.62, y: innerHeight * 0.7 };

  const pointer = document.createElement('div');
  pointer.className = 'tour-pointer';
  pointer.setAttribute('aria-hidden', 'true');
  pointer.innerHTML = ARROW;
  document.body.append(pointer);

  /** Small screens are for fingers, whatever the visitor points with. */
  let touch = false;
  const cast = (target: Element, type: string, more: PointerEventInit = {}) => target.dispatchEvent(new PointerEvent(type, {
    bubbles: true, cancelable: true, composed: true, view: window, pointerId: 77, isPrimary: true,
    clientX: at.x, clientY: at.y, pointerType: touch ? 'touch' : 'mouse', ...more,
  }));

  async function run(tour: string) {
    const stop = new AbortController();
    playing = { tour, stop };
    const { signal } = stop;
    touch = innerWidth < 1024;
    const stage = document.querySelector<HTMLElement>('.stage')!;
    const check = () => { if (signal.aborted) throw new Stopped(); };
    const wait = (ms: number) => new Promise<void>((go, no) => {
      check();
      const end = () => { clearTimeout(timer); no(new Stopped()); };
      const timer = setTimeout(() => { signal.removeEventListener('abort', end); go(); }, ms);
      signal.addEventListener('abort', end, { once: true });
    });
    const say = (text: string) => { check(); tell({ auris: 'step', tour, text }); return wait(350); };
    /** Waits for something to be there and visible. With `text`, the first whose name starts with it. */
    const find = async (css: string, text = ''): Promise<HTMLElement> => {
      for (let tries = 0; tries < 30; tries++) {
        const found = [...document.querySelectorAll<HTMLElement>(css)].find((e) => !e.closest('[data-ghost]') && e.checkVisibility({ visibilityProperty: true }) && (e.getAttribute('aria-label') ?? e.textContent ?? '').trim().startsWith(text));
        if (found) return found;
        await wait(60);
      }
      throw new Stopped(`Nothing like ${css} ${text}`);
    };
    const centre = (e: Element): Point => { const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; };
    /** Moves the pointer in a slight curve, slower over longer ways. */
    const glide = async (to: Point, each?: () => void) => {
      const from = at;
      const way = Math.hypot(to.x - from.x, to.y - from.y);
      // Without motion the pointer is there in one step.
      const time = moves(stage) ? Math.min(950, 320 + way * 0.7) : 1;
      const start = performance.now();
      for (let t = 0; t < 1;) {
        await new Promise(requestAnimationFrame);
        check();
        t = Math.min(1, (performance.now() - start) / time);
        const k = t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2;
        const bend = Math.sin(k * Math.PI) * way * 0.05;
        at = { x: from.x + (to.x - from.x) * k, y: from.y + (to.y - from.y) * k - bend };
        pointer.style.translate = `${at.x - 5}px ${at.y - 3}px`;
        each?.();
      }
    };
    const dip = () => moves(stage) && pointer.firstElementChild!.animate([{ scale: 1 }, { scale: 0.82 }, { scale: 1 }], { duration: 220, easing: ease.in });
    const click = async (target: Element, more: { at?: Point; menu?: boolean; twice?: boolean } = {}) => {
      await glide(more.at ?? centre(target));
      await wait(120);
      dip();
      if (more.menu && touch) {
        cast(target, 'pointerdown', { button: 0, buttons: 1 });
        try { await wait(650); } finally { cast(target, 'pointerup', { button: 0 }); }
      } else if (more.menu) cast(target, 'contextmenu', { button: 2 });
      else for (let n = 1; n <= (more.twice ? 2 : 1); n++) {
        cast(target, 'pointerdown', { button: 0, buttons: 1 });
        cast(target, 'pointerup', { button: 0 });
        // A click on a label would also focus its field, and take the keyboard from the page around.
        cast(target.querySelector('input') ?? target, 'click', { button: 0, detail: n });
        if (n === 2) cast(target, 'dblclick', { detail: 2 });
      }
      await wait(650);
    };
    const drag = async (target: Element, from: Point, to: Point, rest = 320) => {
      await glide(from);
      await wait(120);
      cast(target, 'pointerdown', { button: 0, buttons: 1 });
      try {
        await glide(to, () => cast(target, 'pointermove', { buttons: 1 }));
        await wait(rest); // long enough to see where it will land
      } catch (error) { cast(target, 'pointercancel'); throw error; }
      cast(target, 'pointerup', { button: 0 });
      await wait(750);
    };
    const boot = () => host.boot.peek()!.injector;
    const grip = (e: Element): Point => { const r = e.getBoundingClientRect(); return { x: r.left + r.width * 0.52, y: r.top + 16 }; };
    const dock = (name: string) => find('.dock button', name);
    const windowOf = (name: string) => find('.window', name);

    // Read when the tour starts: the page may have given the frame another size.
    const mode = stage.dataset.mode as Mode;
    const phone = mode === 'compact';
    /** Types the demo code, as a person would. */
    const code = async () => {
      const pad = !!document.querySelector('.entrance[data-pad]:not([data-ghost])');
      if (pad) {
        // What somebody typed before, or a tour that was stopped.
        for (let n = 0; n < DEMO_CODE.length && document.querySelector('.entrance:not([data-ghost]) .lock-dots [data-on]'); n++) await click(await find('.lock-keys button', 'Delete'));
        await say('Enter the demo passcode.');
        for (const key of DEMO_CODE) await click(await find('.lock-keys button', key));
      } else {
        await say('Enter the demo password.');
        const field = await find('.lock-field input') as HTMLInputElement;
        await click(field);
        const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!;
        for (let n = 1; n <= DEMO_CODE.length; n++) {
          set.call(field, DEMO_CODE.slice(0, n));
          field.dispatchEvent(new InputEvent('input', { bubbles: true }));
          await wait(190);
        }
        await click(await find('.lock-field .lock-go'));
      }
    };
    /** Goes on until somebody can log in or unlock, or already has. */
    const wake = async () => {
      for (let tries = 0; tries < 60; tries++) {
        const state = host.power.state.peek();
        if (state === 'login' || state === 'locked' || state === 'active') return state;
        // Somebody who reads the details of the start has to go on from there.
        if (state === 'booting' && document.querySelector('.starting:not([data-ghost]) ol')) await click(await find('.starting [data-first]'));
        else if (state === 'booting' || state === 'restarting' || state === 'stopping') await wait(150);
        else { await say(state === 'sleeping' ? 'Wake it up.' : 'Turn it on.'); await click(await find('.screen [data-first]')); }
      }
      throw new Stopped('The session did not start');
    };
    /** Gets to an empty desktop without closing anything that the visitor has open. */
    const prepare = async () => {
      for (let tries = 0; await wake() !== 'active'; tries++) {
        if (tries > 9) throw new Stopped('The session did not start');
        const state = host.power.state.peek();
        if (document.querySelector('.entrance[data-pad]:not([data-open], [data-ghost])')) await click(await find('.lock-hint'));
        if (document.querySelector('.entrance:not([data-ghost]) :is(.lock-dots, .lock-field)')) await code(); else await click(await find('.screen [data-first]'));
        // Then the screen is lifted away.
        for (let n = 0; n < 30 && host.power.state.peek() === state; n++) await wait(100);
      }
      const desk = boot().get(Desk);
      boot().get(Session).cancel();
      // A banner would cover what the tour presses. It stays in the list.
      const notices = boot().get(Notices);
      const banner = notices.banner.peek();
      if (banner) notices.hide(banner.id);
      (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      desk.show(null);
      desk.go(spaces.list.peek()[0]!.id);
      document.querySelector('.home-pages')?.scrollTo({ left: 0, behavior: 'instant' });
      if (phone) desk.goHome(); else for (const id of desk.order.peek()) desk.minimise(id);
      await wait(500);
    };

    /** From the dock, or on a phone from the home screen. */
    const open = async (name: string) => {
      // An app that is open on another workspace would take the tour there, so it comes here.
      const desk = boot().get(Desk);
      const id = name.toLowerCase() as AppId;
      if (desk.windows.peek()[id] && desk.windows.peek()[id]!.space !== desk.space.peek()) desk.move(id, desk.space.peek());
      if (!phone) return click(await dock(name));
      if (!boot().get(Desk).home.peek()) await click(await find('.home-bar button'));
      await click(await find('.home-apps button', name));
    };
    /** Drags the bar at the bottom of an app. */
    const swipe = async (dx: number, up: number, rest = 0) => {
      const bar = await find('.home-bar');
      const from = centre(bar);
      await drag(bar, from, { x: from.x + dx, y: from.y - up }, rest);
    };

    const acts: Record<string, () => Promise<void>> = {
      unlock: async () => {
        if (await wake() === 'active') {
          await say('Lock the screen. Everything stays open behind it.');
          boot().get(Session).lock();
          await wait(900);
        } else await wait(400); // it may have come only now
        const pad = !!document.querySelector('.entrance[data-pad]:not([data-ghost])');
        if (pad && !document.querySelector('.entrance[data-open]:not([data-ghost])')) {
          await say('Swipe up. A sheet of glass rises over the time.');
          const hint = await find('.lock-hint');
          const from = centre(hint);
          await drag(hint, from, { x: from.x + 12, y: from.y - innerHeight * 0.45 }, 250);
        }
        // Choosing somebody else ends a session that is open, so only before there is one.
        if (host.power.state.peek() === 'login') {
          await say('Several people can share a device. Each has a desktop of their own.');
          await click(await find('.lock-who button', 'Noor'));
          await click(await find('.lock-who button', 'Mira'));
        }
        if (!document.querySelector('.entrance:not([data-ghost]) :is(.lock-dots, .lock-field)')) return click(await find('.screen [data-first]'));
        await code();
        await wait(1200);
        if (host.power.state.peek() !== 'active') throw new Stopped('It did not unlock');
      },
      // For screens with a pointer and room: windows.
      windows: async () => {
        await say('Open Files from the dock.');
        await open('Files');
        await say('Open the editor as well.');
        await open('Editor');
        await say('Drag a window to the edge, and it takes half of the screen.');
        const editor = await windowOf('Editor');
        await drag(editor, grip(editor), { x: innerWidth - 2, y: innerHeight * 0.45 });
        await say('The other half is free for Files.');
        const files = await windowOf('Files');
        await drag(files, grip(files), { x: 2, y: innerHeight * 0.45 });
        await say('Pull it away, and it has its own size again.');
        await drag(files, grip(files), { x: innerWidth * 0.42, y: innerHeight * 0.2 });
      },
      // For the others: one app at a time, and the way between them.
      apps: async () => {
        await say(phone ? 'Open an app from the home screen.' : 'Open Files from the dock. It fills the screen.');
        await open('Files');
        if (phone) {
          await say('Swipe up from the bottom to go home.');
          await swipe(0, innerHeight * 0.4);
        }
        await say(phone ? 'Open another one.' : 'Open the editor. Files waits behind it.');
        await open('Editor');
        if (phone) {
          await say('Swipe sideways to go to the one before.');
          await swipe(innerWidth * 0.42, 0);
          await say('Swipe up and hold to see all open apps.');
          await swipe(0, innerHeight * 0.3, 650);
        } else {
          await say('The overview shows everything that is open.');
          await click(await dock('Overview'));
        }
        await wait(500);
        await say('Tap one to go there.');
        await click(await find('.card-open', phone ? 'Show Editor' : 'Show Files'));
      },
      files: async () => {
        await say('Open Files.');
        await open('Files');
        const files = '.window[aria-label="Files"]';
        await click(await find(`${files} :is(.sidebar, .tab-bar) button`, 'Documents'));
        await say('Group what is in a folder by its kind.');
        await click(await find(`${files} [aria-label="Sort and group"]`));
        await click(await find('.menu [role^="menuitem"]', 'Group by kind'));
        await say(touch ? 'Hold anything to see what you can do with it.' : 'Right click anything to see what you can do with it.');
        const file = await find(`${files} [id="file-welcome.md"]`);
        await click(file);
        await click(file, { menu: true });
        await click(await find('.menu [role^="menuitem"]', 'Show info'));
        await wait(900);
        const close = document.querySelector('.dialog:not([data-ghost]) button, [role="dialog"]:not([data-ghost]) button');
        if (close) await click(close);
      },
      write: async () => {
        await say('Open the editor.');
        await open('Editor');
        const note = await find('.window[aria-label="Editor"] textarea') as HTMLTextAreaElement;
        const { left, top } = note.getBoundingClientRect();
        await click(note, { at: { x: left + 120, y: top + 24 } });
        await say('Write a note.');
        // React listens to the field's own setter, so a value set from outside has to go around it.
        const set = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!;
        const before = note.value && `${note.value}\n\n`;
        const text = 'Ideas for the desktop\n\n- Calm by default\n- Nothing hidden\n- Every window where you left it';
        for (let n = 1; n <= text.length; n++) {
          set.call(note, before + text.slice(0, n));
          note.dispatchEvent(new InputEvent('input', { bubbles: true }));
          note.scrollTop = note.scrollHeight;
          await wait(text[n - 1] === '\n' ? 150 : 32);
        }
        await say('Save it. The editor says when something is not saved yet.');
        await click(await find('.window[aria-label="Editor"] .toolbar button', 'Save'));
      },
      spaces: async () => {
        await say('The overview shows every workspace and what is open in it.');
        await open('Files');
        await click(await dock('Overview'));
        if (spaces.list.peek().length === 1) {
          await say('Add a workspace for something else.');
          await click(await find('.space-add'));
        }
        await say('Go there. Files stays where it was.');
        const all = document.querySelectorAll('.overview:not([data-ghost]) .space-open');
        await click(all[all.length - 1] ?? await find('.space-open'));
        await open('Monitor');
        await say('And back again.');
        await click(await dock('Overview'));
        await click(await find('.space-open'));
      },
      look: async () => {
        const { mode, accent, dock: edge } = settings.prefs.peek();
        try {
          await say('Settings change the whole system at once.');
          await open('Settings');
          const pane = '.window[aria-label="Settings"]';
          // On a phone the list of sections may be there, or still the section from the last time.
          const back = document.querySelector(`${pane} .back`);
          if (back) await click(back);
          await click(await find(`${pane} .sidebar button`, 'Appearance'));
          await say('Dark or light.');
          await click(await find(`${pane} .segmented label`, document.querySelector('.stage-area[data-scheme="dark"]') ? 'Light' : 'Dark'));
          if (phone) {
            await say('Choose a colour for what you can press.');
            await click(await find(`${pane} .swatches label:not(:has(:checked))`));
          } else {
            await say('The dock can sit on any edge.');
            await click(await find(`${pane} .sidebar button`, 'Desktop & Dock'));
            await click(await find(`${pane} .segmented label`, 'Left'));
          }
          await wait(700);
          await say('Everything goes back to how you had it.');
          await wait(900);
        } finally { settings.patch({ mode, accent, dock: edge }); }
      },
    };
    // A page that shows another screen than it asks a tour for gets an end, not a broken tour.
    const fits = tour === 'unlock' || (mode === 'expanded' ? tour !== 'apps' : tour !== 'windows' && !(phone && tour === 'spaces'));

    let done = false;
    let theirs: Partial<Preferences> = {};
    try {
      if (!Object.hasOwn(acts, tour) || !fits) return;
      pointer.toggleAttribute('data-touch', touch);
      // The screen may have changed since the last time.
      if (at.x > innerWidth || at.y > innerHeight) at = { x: innerWidth * 0.62, y: innerHeight * 0.7 };
      pointer.style.translate = `${at.x - 5}px ${at.y - 3}px`;
      pointer.dataset.on = '';
      // A question that nobody answered would stay on top of everything.
      host.boot.peek()?.injector.get(Session).cancel();
      if (tour !== 'unlock') await prepare();
      // It shows the way that a phone comes with. The visitor's own choice is back at the end.
      if (phone && tour !== 'unlock') {
        const { apps, navigation } = settings.prefs.peek();
        theirs = { apps, navigation };
        settings.patch({ apps: 'home', navigation: 'gestures' });
      }
      await acts[tour]!();
      done = true;
    } catch (error) {
      if (!(error instanceof Stopped)) throw error;
      if (error.message) console.warn(`Tour stopped: ${error.message}`);
    } finally {
      playing = null;
      settings.patch(theirs);
      delete pointer.dataset.on;
      tell({ auris: 'end', tour, done });
    }
  }

  let queue = Promise.resolve();
  /** Counts what the page asked for. A tour that still waits for its turn is dropped when something newer comes. */
  let asked = 0;
  addEventListener('message', ({ source, data }) => {
    if (source !== parent || typeof data !== 'object' || !data) return;
    if (data.auris === 'stop') { asked++; playing?.stop.abort(); }
    if (data.auris === 'play' && typeof data.tour === 'string') {
      const mine = ++asked;
      playing?.stop.abort();
      queue = queue.then(() => (mine === asked ? run(data.tour) : tell({ auris: 'end', tour: data.tour, done: false }))).catch(reportError);
    }
  });
  // The visitor takes over by touching anything.
  for (const type of ['pointerdown', 'keydown']) addEventListener(type, (e) => { if (e.isTrusted) playing?.stop.abort(); }, true);
  tell({ auris: 'ready' });
}
