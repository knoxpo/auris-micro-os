import { Copy, FolderPlus, Pencil, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { Button, Dialog, MenuButton, OverlayContext, Progress, Segmented, Slider, Switch, TextField } from './components.tsx';
import { AppIcon } from './icons.tsx';
import { defaultPreferences, resolveTheme, themeVars } from './tokens.ts';
import { Wallpaper } from './Wallpaper.tsx';

const env = { dark: false, reducedMotion: false, moreContrast: false, reducedTransparency: false, touch: false };

function Specimen({ mode, transparency, contrast }: { mode: 'light' | 'dark'; transparency: 'full' | 'reduced'; contrast: 'standard' | 'increased' }) {
  const prefs = { ...defaultPreferences, mode, transparency, contrast };
  const theme = resolveTheme(prefs, env);
  const [roots, setRoots] = useState<{ root: HTMLElement | null; below: HTMLElement | null }>({ root: null, below: null });
  const [on, setOn] = useState(true);
  const [value, setValue] = useState(62);
  const [view, setView] = useState<'day' | 'week'>('day');
  const [dialog, setDialog] = useState(false);
  return (
    <OverlayContext value={roots}>
      <section className="specimen" style={{ ...themeVars(theme, prefs), colorScheme: mode }} data-scheme={mode} data-contrast={theme.high ? 'high' : undefined}>
        <Wallpaper scheme={mode} />
        <div ref={(below) => { if (below && roots.below !== below) setRoots((r) => ({ ...r, below })); }}>
          <h2 className="float">{mode}, {transparency} transparency, {contrast} contrast</h2>
          <div className="lab-card">
            <div><Button variant="primary">Save</Button> <Button>Duplicate</Button> <Button variant="subtle">Cancel</Button> <Button variant="danger" onClick={() => setDialog(true)}>Delete</Button></div>
            <div><Button variant="primary" disabled>Save</Button> <Button disabled>Duplicate</Button> <Button busy>Saving</Button></div>
            <div><Switch checked={on} onChange={setOn} aria-label="Switch" /> <Switch checked={false} disabled onChange={() => {}} aria-label="Disabled switch" /> <Segmented label="Range" value={view} onChange={setView} options={[['day', 'Day'], ['week', 'Week']]} /></div>
            <Slider aria-label="Opacity" value={value} onChange={setValue} unit="%" />
            <TextField label="Folder name" defaultValue="Specimens" hint="Up to 128 characters." />
            <TextField label="Folder name" defaultValue="a/b" error="A name cannot contain a slash." />
            <Progress label="Copying strata-survey" value={0.4} />
          </div>
          <div className="lab-float float">
            {['files', 'editor', 'terminal', 'settings', 'monitor'].map((id) => <AppIcon key={id} id={id} />)}
            <MenuButton label="Actions" items={[
              { label: 'New folder', icon: <FolderPlus size={15} />, run: () => {} }, { label: 'Rename', icon: <Pencil size={15} />, shortcut: 'F2', run: () => {} },
              { label: 'Copy', icon: <Copy size={15} />, disabled: true, run: () => {} }, 'separator', { label: 'Move to Trash', icon: <Trash2 size={15} />, danger: true, run: () => setDialog(true) },
            ]}>Actions</MenuButton>
          </div>
        </div>
        <div className="stage-overlays" ref={(root) => { if (root && roots.root !== root) setRoots((r) => ({ ...r, root })); }} />
        {dialog && <Dialog title="Move “field-journal.md” to Trash?" description="You can restore it from Trash later." onDismiss={() => setDialog(false)} actions={<><Button onClick={() => setDialog(false)}>Cancel</Button><Button variant="danger" onClick={() => setDialog(false)}>Move to Trash</Button></>} />}
      </section>
    </OverlayContext>
  );
}

export default function Lab() {
  return (
    <div className="lab">
      {(['light', 'dark'] as const).flatMap((mode) => [
        <Specimen key={`${mode}1`} mode={mode} transparency="full" contrast="standard" />,
        <Specimen key={`${mode}2`} mode={mode} transparency="reduced" contrast="standard" />,
        <Specimen key={`${mode}3`} mode={mode} transparency="full" contrast="increased" />,
      ])}
    </div>
  );
}
