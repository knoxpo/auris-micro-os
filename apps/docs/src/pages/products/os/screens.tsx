import { type CSSProperties, useState } from 'react';
import { visitorDevice } from '@/data/simulator';

type Rect = [left: number, top: number, width: number, height: number];
type Part = 'bar' | 'first' | 'second' | 'widgets' | 'dock';
const names: Record<Part, string> = { bar: 'Status bar', first: 'App', second: 'Another app', widgets: 'Widgets', dock: 'Dock' };

/** Where each part is, in percent of the screen. A part without a place is not shown. The simulator decides; see its `src/core/wm.ts`. */
const devices: Array<{ name: string; shape: [width: number, height: number]; parts: Partial<Record<Part, Rect>>; notes: Array<[title: string, text: string]>; dock?: string }> = [
  {
    name: 'Desktop',
    shape: [100, 62.5],
    parts: { bar: [0, 0, 100, 5], first: [3, 9, 50, 62], second: [26, 20, 48, 62], widgets: [79, 9, 18, 42], dock: [32, 88, 36, 9] },
    notes: [
      ['Windows overlap', 'Move them, resize them, or drop one on an edge to give it half of the screen.'],
      ['The dock goes where you like', 'Drag it to any side of the screen.'],
      ['Menus are at the top', 'The status bar holds the menus of the app in front.'],
    ],
  },
  {
    name: 'Tablet',
    shape: [47, 64],
    parts: { bar: [0, 0, 100, 4], first: [2, 6, 96, 82], dock: [24, 91, 52, 7] },
    notes: [
      ['One app at a time', 'It fills the screen. Turn the tablet, and there is room for more than one.'],
      ['The dock stays', 'With larger targets, because fingers are larger than a pointer.'],
      ['Widgets wait behind', 'They are back as soon as no app is in front.'],
    ],
  },
  {
    name: 'Phone',
    shape: [30, 64],
    parts: { bar: [0, 0, 100, 5], first: [0, 5, 100, 89], dock: [32, 96.500, 36, 1.2] },
    dock: 'Home bar',
    notes: [
      ['No dock', 'Your apps are on the home screen. An open app has the whole phone.'],
      ['One bar at the bottom', 'Tap it or swipe up to go home. Swipe sideways to change the app.'],
      ['The same app', 'Turn your phone or change the window, and your text and your place are still there.'],
    ],
  },
];

/** The same five parts on three screens. They move from one layout to the next, so the eye can follow each. */
export function Screens() {
  const [at, setAt] = useState(() => ['desktop', 'tablet', 'phone'].indexOf(visitorDevice()));
  const { shape, parts, notes, dock } = devices[at];
  return (
    <div className="au-wire">
      <div className="au-wire-choice" role="group" aria-label="Screen">
        {devices.map(({ name }, i) => (
          <button key={name} type="button" aria-pressed={i === at} onClick={() => setAt(i)}>
            {name}
          </button>
        ))}
      </div>
      <div className="au-wire-room">
        <div className="au-wire-screen" style={{ width: `${shape[0]}%`, height: `${(shape[1] / 64) * 100}%` }} role="img" aria-label={`A drawing of the ${devices[at].name.toLowerCase()} layout: ${Object.keys(parts).map((part) => (part === 'dock' && dock) || names[part as Part]).join(', ')}`}>
          {(Object.keys(names) as Part[]).map((part) => {
            // A part that is not there leaves from where it was on the desktop.
            const [left, top, width, height] = parts[part] ?? (devices[0].parts[part] as Rect);
            const place: CSSProperties = { left: `${left}%`, top: `${top}%`, width: `${width}%`, height: `${height}%` };
            return (
              <div key={part} data-part={part} data-away={!parts[part] || undefined} style={place}>
                <span>{part === 'dock' && dock ? '' : names[part]}</span>
              </div>
            );
          })}
        </div>
      </div>
      <ul>
        {notes.map(([title, text]) => (
          <li key={title}>
            <h3>{title}</h3>
            <p>{text}</p>
          </li>
        ))}
      </ul>
    </div>
  );
}
