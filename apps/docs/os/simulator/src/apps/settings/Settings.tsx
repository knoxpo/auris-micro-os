import { signal } from '@joinbud/delta';
import { useDeltaValue } from '@joinbud/delta-react';
import { service } from '@joinbud/di';
import { useInject } from '@joinbud/react';
import { Accessibility, ChevronLeft, ChevronRight, Info, Leaf, Palette, PanelBottom } from 'lucide-react';
import { type ReactNode, useId, useLayoutEffect, useRef } from 'react';
import type { AppMenu } from '../catalog.tsx';
import { Settings } from '../../platform/settings.ts';
import { Button, Glass, IconButton, onScrolled, Segmented, Slider, Switch } from '../../prism/components.tsx';
import { AurisMark } from '../../prism/icons.tsx';
import { type Accent, accents, type DockEdge, type Material, materials } from '../../prism/tokens.ts';
import { fade, useTravel } from '../../prism/motion.ts';
import { canRefract } from '../../prism/lens.ts';
import { useWindowWidth } from '../../prism/window-width.ts';

type Section = 'appearance' | 'desktop' | 'power' | 'accessibility' | 'about';
export const SettingsState = service(() => ({ section: signal<Section | null>(null) }), { name: 'SettingsState' });

const sections = [['appearance', 'Appearance', Palette], ['desktop', 'Desktop & Dock', PanelBottom], ['power', 'Power & Effects', Leaf], ['accessibility', 'Accessibility', Accessibility], ['about', 'About', Info]] as const;

type Described = { 'aria-describedby': string | undefined };
export const settingsMenus: AppMenu[] = [{
  label: 'Go',
  items: (app) => sections.map(([id, label, Icon]) => ({ label, icon: <Icon size={15} />, run: () => app.get(SettingsState).section.set(id) })),
}];

function Row({ label, hint, children }: { label: string; hint?: string; children: (ids: { id: string } & Described) => ReactNode }) {
  const id = useId();
  return (
    <div className="row">
      <div><label className="row-label" htmlFor={id}>{label}</label>{hint && <p id={`${id}-h`}>{hint}</p>}</div>
      {children({ id, 'aria-describedby': hint ? `${id}-h` : undefined })}
    </div>
  );
}
/** A row whose control is a radio group. A label element can only name a single control. */
function GroupRow({ label, hint, children }: { label: string; hint?: string; children: (ids: { 'aria-labelledby': string } & Described) => ReactNode }) {
  const id = useId();
  return (
    <div className="row">
      <div><span className="row-label" id={id}>{label}</span>{hint && <p id={`${id}-h`}>{hint}</p>}</div>
      {children({ 'aria-labelledby': id, 'aria-describedby': hint ? `${id}-h` : undefined })}
    </div>
  );
}

function Appearance() {
  const settings = useInject(Settings);
  const p = useDeltaValue(settings.prefs);
  return (
    <>
      <div className="group">
      <GroupRow label="Theme">{(ids) => <Segmented {...ids} value={p.mode} onChange={(mode) => fade(() => settings.patch({ mode }))} options={[['system', 'Auto'], ['light', 'Light'], ['dark', 'Dark']]} />}</GroupRow>
      <GroupRow label="Accent">
        {(ids) => (
          <div className="swatches" role="radiogroup" {...ids}>
            {(Object.keys(accents) as Accent[]).map((accent) => (
              <label key={accent} title={accents[accent].label}>
                <input type="radio" name="accent" checked={p.accent === accent} onChange={() => fade(() => settings.patch({ accent }))} aria-label={accents[accent].label} />
                <span style={{ background: `light-dark(${accents[accent].light[0]}, ${accents[accent].dark[0]})` }} />
              </label>
            ))}
          </div>
        )}
      </GroupRow>
      </div>
      <h3>Glass</h3>
      <div className="group">
      <Row label="Material" hint="Used by the dock, sidebars and menus.">
        {(ids) => <select {...ids} value={p.material} onChange={(e) => settings.patch({ material: e.target.value as Material })}>{(Object.keys(materials) as Material[]).map((m) => <option key={m} value={m}>{materials[m].label}</option>)}</select>}
      </Row>
      <Row label="Opacity" hint="Glass behind text stays readable at any setting.">{(ids) => <Slider {...ids} value={p.glassOpacity} unit="%" disabled={p.material === 'solid'} onChange={(glassOpacity) => settings.patch({ glassOpacity })} />}</Row>
      <Row label="Blur">{(ids) => <Slider {...ids} value={p.blur} unit="%" disabled={p.material === 'solid' || p.material === 'matte'} onChange={(blur) => settings.patch({ blur })} />}</Row>
      <GroupRow label="Shadows">{(ids) => <Segmented {...ids} value={p.shadow} onChange={(shadow) => settings.patch({ shadow })} options={[['none', 'None'], ['subtle', 'Subtle'], ['regular', 'Regular']]} />}</GroupRow>
      <Row label="Liquid edges" hint={canRefract ? 'Glass bends what passes behind its edges. Needs some blur, and is off with reduced transparency or increased contrast.' : 'This browser cannot bend light. Chrome and Edge can.'}>{(ids) => <Switch {...ids} checked={canRefract && p.refraction && !p.saving} disabled={!canRefract || p.saving || p.material === 'solid' || p.material === 'matte'} onChange={(refraction) => settings.patch({ refraction })} />}</Row>
      </div>
      <h3>Layout</h3>
      <div className="group">
      <Row label="Density" hint="Auto uses larger controls on touch screens.">
        {(ids) => <select {...ids} value={p.density} onChange={(e) => settings.patch({ density: e.target.value as typeof p.density })}><option value="auto">Auto</option><option value="compact">Compact</option><option value="regular">Regular</option><option value="comfortable">Comfortable</option></select>}
      </Row>
      </div>
      <div className="foot"><p>Changes apply everywhere at once.</p><Button variant="subtle" className="link" onClick={() => fade(settings.reset)}>Reset appearance</Button></div>
    </>
  );
}

const edges: readonly (readonly [DockEdge, string])[] = [['left', 'Left'], ['bottom', 'Bottom'], ['right', 'Right'], ['top', 'Top']];
function DesktopSection() {
  const settings = useInject(Settings);
  const p = useDeltaValue(settings.prefs);
  return (
    <>
      <div className="group">
      <GroupRow label="Dock position" hint="You can also drag the dock to any edge.">{(ids) => <Segmented {...ids} value={p.dock} onChange={(dock) => settings.patch({ dock })} options={edges} />}</GroupRow>
      <GroupRow label="Wallpaper">{(ids) => <Segmented {...ids} value={p.wallpaper} onChange={(wallpaper) => fade(() => settings.patch({ wallpaper }))} options={[['dawn', 'Dawn'], ['solid', 'Plain']]} />}</GroupRow>
      </div>
      <div className="foot"><p>Phone screens have no dock. Apps are on the home screen.</p></div>
    </>
  );
}

function PowerSection() {
  const settings = useInject(Settings);
  const p = useDeltaValue(settings.prefs);
  return (
    <>
      <div className="group">
      <Row label="Power saving" hint="Turns off all the effects below at once. Your choices come back when you turn it off.">{(ids) => <Switch {...ids} checked={p.saving} onChange={(saving) => settings.patch({ saving })} />}</Row>
      </div>
      <h3>Effects</h3>
      <div className="group">
      <Row label="Animations" hint="Windows, menus and pages move as they open and close.">{(ids) => <Switch {...ids} checked={!p.saving && p.motion !== 'reduced'} disabled={p.saving} onChange={(on) => settings.patch({ motion: on ? 'system' : 'reduced' })} />}</Row>
      <Row label="Transparency and blur" hint="The dock, menus and sidebars let the wallpaper through.">{(ids) => <Switch {...ids} checked={!p.saving && p.transparency !== 'reduced'} disabled={p.saving} onChange={(on) => settings.patch({ transparency: on ? 'system' : 'reduced' })} />}</Row>
      <Row label="Shadows">{(ids) => <Switch {...ids} checked={!p.saving && p.shadow !== 'none'} disabled={p.saving} onChange={(on) => settings.patch({ shadow: on ? 'subtle' : 'none' })} />}</Row>
      </div>
      <div className="foot"><p>Blur is the most demanding effect. If your browser asks for less motion or transparency, Auris already follows it.</p></div>
    </>
  );
}

function AccessibilitySection() {
  const settings = useInject(Settings);
  const p = useDeltaValue(settings.prefs);
  return (
    <>
      <div className="group">
      <GroupRow label="Motion">{(ids) => <Segmented {...ids} value={p.motion} onChange={(motion) => settings.patch({ motion })} options={[['system', 'Auto'], ['full', 'Full'], ['reduced', 'Reduced']]} />}</GroupRow>
      <GroupRow label="Transparency" hint="Reduced makes every surface solid.">{(ids) => <Segmented {...ids} value={p.transparency} onChange={(transparency) => settings.patch({ transparency })} options={[['system', 'Auto'], ['full', 'Full'], ['reduced', 'Reduced']]} />}</GroupRow>
      <GroupRow label="Contrast" hint="Increased strengthens text, lines and edges.">{(ids) => <Segmented {...ids} value={p.contrast} onChange={(contrast) => settings.patch({ contrast })} options={[['system', 'Auto'], ['standard', 'Standard'], ['increased', 'Increased']]} />}</GroupRow>
      </div>
      <div className="foot"><p>Auto follows your browser. These settings override the look chosen in Appearance.</p></div>
    </>
  );
}

const About = () => (
  <div className="about">
    <AurisMark size={56} />
    <h3>Auris Experience</h3>
    <p>A preview of how Auris OS could look and behave, built with JoinBud and running in your browser.</p>
    <p>Auris OS is coming soon. This is a simulation of the vision for its desktop. There is no Auris kernel here, and it cannot control your computer. Startup, power, devices and system figures are simulated.</p>
  </div>
);

export function SettingsView() {
  const { section } = useInject(SettingsState);
  const chosen = useDeltaValue(section);
  const narrow = useWindowWidth() === 'narrow';
  // Wide windows always show a section. Narrow ones start at the list.
  const active = chosen ?? (narrow ? null : 'appearance');
  // In a narrow window the pressed button disappears, so focus moves to what replaced it.
  const box = useRef<HTMLDivElement>(null);
  const focusNext = useRef<string | null>(null);
  const show = (next: Section | null) => {
    if (narrow) focusNext.current = next ? 'h2' : `[data-section='${active}']`;
    section.set(next);
  };
  useLayoutEffect(() => {
    if (!focusNext.current) return;
    box.current!.querySelector<HTMLElement>(focusNext.current)?.focus({ preventScroll: true });
    focusNext.current = null;
  }, [active]);
  const body = useRef<HTMLDivElement>(null);
  useTravel(body, active ?? '', narrow && active ? 1 : 0);
  const Body = active && { appearance: Appearance, desktop: DesktopSection, power: PowerSection, accessibility: AccessibilitySection, about: About }[active];
  const title = sections.find(([id]) => id === active)?.[1];
  return (
    <div className="settings" ref={box}>
      {(!narrow || !active) && (
        <nav className="sidebar" aria-label="Settings sections">
          {narrow && <h2 className="large-title">Settings</h2>}
          <div className="nav-group">
          {sections.map(([id, name, Icon]) => (
            <button key={id} type="button" data-section={id} aria-current={id === active || undefined} onClick={() => show(id)}><Icon size={16} />{name}{narrow && <ChevronRight className="end" size={16} />}</button>
          ))}
          </div>
        </nav>
      )}
      {Body && (
        <div className="settings-main" key={active}>
          <div className="toolbar">
            {narrow && <Glass><IconButton label="Back to Settings" className="back" onClick={() => show(null)}><ChevronLeft size={20} /></IconButton></Glass>}
            <Glass className="bar-title" aria-hidden="true">{title}</Glass>
          </div>
          <div className="settings-body" ref={body} onScroll={onScrolled}>
            <h2 tabIndex={-1}>{title}</h2>
            <Body />
          </div>
        </div>
      )}
    </div>
  );
}
