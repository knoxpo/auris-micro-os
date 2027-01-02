import { useDeltaValue } from '@joinbud/delta-react';
import { InjectionProvider, useInject } from '@joinbud/react';
import { type CSSProperties, useEffect, useMemo, useState, useSyncExternalStore } from 'react';
import type { Mode } from '../core/wm.ts';
import type { Host } from '../platform/host.ts';
import { Notices } from '../platform/notices.ts';
import { Settings } from '../platform/settings.ts';
import { OverlayContext } from '../prism/components.tsx';
import { ContextMenus } from '../prism/context-menu.tsx';
import { type Environment, resolveTheme, themeVars, wallpaper } from '../prism/tokens.ts';
import { DemoMenu } from './DemoMenu.tsx';
import { paintEdge } from './edge.ts';
import { SaveQuestion, Screens } from './Screens.tsx';
import { Shell } from './Shell.tsx';
import { Stage } from './Stage.tsx';

const queries = {
  dark: '(prefers-color-scheme: dark)', reducedMotion: '(prefers-reduced-motion: reduce)', moreContrast: '(prefers-contrast: more)',
  reducedTransparency: '(prefers-reduced-transparency: reduce)', /** In a frame drawn as a phone or a tablet, a mouse stands in for the finger. */
  touch: parent === window ? '(pointer: coarse)' : '(pointer: coarse), (max-width: 1023px)',
} as const;
const media = Object.entries(queries).map(([key, query]) => [key, matchMedia(query)] as const);
const subscribe = (change: () => void) => {
  for (const [, m] of media) m.addEventListener('change', change);
  return () => { for (const [, m] of media) m.removeEventListener('change', change); };
};
/** The browser's own preferences, as a string so React can compare snapshots. */
const useEnvironment = (): Environment => {
  const flags = useSyncExternalStore(subscribe, () => media.map(([, m]) => +m.matches).join(''));
  return useMemo(() => Object.fromEntries(media.map(([key], i) => [key, flags[i] === '1'])) as unknown as Environment, [flags]);
};

export function useTheme(touch: boolean) {
  const prefs = useDeltaValue(useInject(Settings).prefs);
  const env = useEnvironment();
  return useMemo(() => {
    const theme = resolveTheme(prefs, { ...env, touch: env.touch || touch });
    return {
      theme,
      style: { ...themeVars(theme, prefs), colorScheme: theme.scheme } as CSSProperties,
      data: { 'data-scheme': theme.scheme, 'data-density': theme.density, 'data-contrast': theme.high ? 'high' : undefined, 'data-solid': theme.solid ? '' : undefined, 'data-saving': prefs.saving ? '' : undefined, 'data-flat': theme.blur ? undefined : '', 'data-refract': prefs.refraction ? '' : undefined, 'data-nav': prefs.navigation },
    };
  }, [prefs, env, touch]);
}

export function App({ host, embedded }: { host: Host; embedded: boolean }) {
  const boot = useDeltaValue(host.boot);
  const state = useDeltaValue(host.power.state);
  const settings = useInject(Settings);
  const { brightness, wallpaper: backdrop } = useDeltaValue(settings.prefs);
  const session = state === 'active' || state === 'locked' || state === 'sleeping';
  const [requested, setRequested] = useState<'auto' | Mode>('auto');
  const [roots, setRoots] = useState<{ root: HTMLElement | null; below: HTMLElement | null }>({ root: null, below: null });
  const [hostRoot, setHostRoot] = useState<HTMLElement | null>(null);
  const { theme, style, data } = useTheme(requested === 'compact' || requested === 'medium');
  const framed = requested !== 'auto';
  const top = backdrop === 'dawn' ? wallpaper[theme.scheme].sky[0] : theme.palette.canvas;
  useEffect(() => paintEdge('base', framed ? (theme.scheme === 'light' ? '#D9DFE6' : '#050608') : !session && state !== 'login' || state === 'sleeping' ? '#04070B' : top), [framed, state, backdrop, theme]);
  return (
    <OverlayContext value={roots}>
      <div className="host" style={{ ...style, '--top-colour': top } as CSSProperties} {...data}>
        <ContextMenus>
        <Stage requested={requested} style={style} data={data} onRoots={setRoots}>
          {({ mode, size, safe, keyboard }) => {
            const screens = <Screens host={host} scheme={theme.scheme} pad={mode !== 'expanded' || theme.density === 'comfortable'} />;
            return (
              <>
                {boot ? (
                  <InjectionProvider key={boot.id} injector={boot.injector}>
                    {session && <Shell mode={mode} size={size} safe={safe} keyboard={keyboard} scheme={theme.scheme} touch={theme.density === 'comfortable'} framed={framed} active={state === 'active'} />}
                    {screens}
                    <SaveQuestion />
                  </InjectionProvider>
                ) : screens}
                {brightness < 100 && <div className="dimmer" style={{ opacity: (1 - brightness / 100) * 0.85 }} />}
              </>
            );
          }}
        </Stage>
        </ContextMenus>
        {/* The demo's own menus and dialogs cover the whole page, not just the simulated screen. */}
        <div className="stage-overlays" ref={setHostRoot} />
        {!embedded && <OverlayContext value={{ root: hostRoot, below: roots.below }}><DemoMenu requested={requested} onRequest={setRequested} onReset={settings.reset} onFail={host.failNext} onNotify={!session ? undefined : () => boot?.injector.get(Notices).push({ title: 'Test notification', body: 'Press it to open Files, or dismiss it.', app: 'files' })} /></OverlayContext>}
      </div>
    </OverlayContext>
  );
}
