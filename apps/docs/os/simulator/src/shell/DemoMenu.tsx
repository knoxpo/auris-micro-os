import { ArrowLeft, Bell, Check, ChevronDown, CircleHelp, RotateCcw, TriangleAlert } from 'lucide-react';
import { useState } from 'react';
import { devices, type Mode } from '../core/wm.ts';
import { Button, Dialog, MenuButton } from '../prism/components.tsx';

type Requested = 'auto' | Mode;
const modes: [Requested, string][] = [['auto', 'Fit this window'], ...Object.entries(devices).map(([id, d]) => [id as Mode, `${d.label} screen`] as [Mode, string])];

/** An installed app has no Back button of a browser. The page around this one is a folder up. */
const installed = matchMedia('(display-mode: standalone), (display-mode: fullscreen)').matches;

/** The demo's own control. It sits outside the simulated system, so no window, lock screen or dialog can cover it. */
export function DemoMenu({ requested, onRequest, onReset, onNotify, onFail }: { requested: Requested; onRequest: (m: Requested) => void; onReset: () => void; /** Missing when nobody is logged in. */ onNotify: (() => void) | undefined; onFail: () => void }) {
  const [about, setAbout] = useState(false);
  return (
    <div className="demo">
      <MenuButton
        label="Coming soon: simulation options" className="demo-button"
        items={[
          ...modes.map(([id, label]) => ({ label, icon: requested === id ? <Check size={15} /> : null, checked: requested === id, run: () => onRequest(id) })),
          'separator',
          { label: 'Send a test notification', icon: <Bell size={15} />, disabled: !onNotify, run: () => onNotify?.() },
          { label: 'Make the next start fail', icon: <TriangleAlert size={15} />, run: onFail },
          { label: 'Reset appearance', icon: <RotateCcw size={15} />, run: onReset },
          { label: 'About this simulation', icon: <CircleHelp size={15} />, run: () => setAbout(true) },
          ...(installed ? [{ label: 'Back to the website', icon: <ArrowLeft size={15} />, run: () => location.assign('../') }] : []),
        ]}
      >
        Coming soon<ChevronDown size={12} strokeWidth={2.5} />
      </MenuButton>
      {about && (
        <Dialog
          title="About this simulation" onDismiss={() => setAbout(false)}
          description="Auris OS is coming soon, with a kernel of its own. There is nothing to install yet. This page shows how its desktop could look and behave. It is a web app: it cannot control your computer, and its devices, power and system figures are simulated."
          actions={<Button variant="primary" onClick={() => setAbout(false)}>Close</Button>}
        />
      )}
    </div>
  );
}
