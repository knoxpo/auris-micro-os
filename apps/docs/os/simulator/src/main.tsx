import '@fontsource-variable/inter/opsz.css';
import '@fontsource-variable/noto-sans-mono';
import './prism/prism.css';
import { InjectionProvider } from '@joinbud/react';
import { lazy, Suspense } from 'react';
import { flushSync } from 'react-dom';
import { createRoot } from 'react-dom/client';
import { createHost } from './platform/host.ts';
import { Notices } from './platform/notices.ts';
import { Runtime } from './platform/runtime.ts';
import { Spaces } from './platform/spaces.ts';
import { App } from './shell/App.tsx';
import { Desk } from './shell/desk.ts';
import { Session } from './shell/session.ts';

/** Shown in a frame of another page, which then has the tours and the way to a full window. */
const embedded = parent !== window;
if (embedded) {
  document.documentElement.dataset.embedded = '';
  // A frame must not take the keyboard from the page around it. Once the visitor is inside, focus moves as always.
  const focus = HTMLElement.prototype.focus;
  HTMLElement.prototype.focus = function (options) { if (document.hasFocus()) focus.call(this, options); };
}

const host = createHost({
  providers: [Runtime, Desk, Notices, Session],
  flush: flushSync,
  enter: (boot) => {
    const desk = boot.get(Desk);
    desk.go(boot.get(Spaces).list.peek()[0]!.id); // the workspaces are those of whoever logged in
    desk.open('files');
    desk.goHome(); // phones start at the home screen
    boot.get(Notices).push({ title: 'Welcome to Auris', body: 'Notifications and quick controls open from the top of the screen.' });
  },
});
host.power.send('power-on');

// Closing or reloading the tab is outside the simulation. The browser asks in its own words, and only if the page was used.
// In a frame it would hold somebody on a page that they only read, for a note that a tour may have typed.
if (!embedded) addEventListener('beforeunload', (e) => {
  const runtime = host.boot.peek()?.injector.get(Runtime);
  if (runtime?.ids.peek().some((id) => runtime.unsaved(id))) e.preventDefault();
});

// Component lab: `bun run dev`, then open /?lab
const Lab = import.meta.env.DEV && new URLSearchParams(location.search).has('lab') ? lazy(() => import('./prism/Lab.tsx')) : null;
createRoot(document.getElementById('root')!).render(
  <InjectionProvider injector={host.root}>{Lab ? <Suspense><Lab /></Suspense> : <App host={host} embedded={embedded} />}</InjectionProvider>,
);
if (embedded) void import('./shell/tour.ts').then(({ tours }) => tours(host));
