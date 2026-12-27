import { Plug, RotateCcw } from 'lucide-react';
import { useState } from 'react';
import { Link } from 'react-router';
import BootSlots from '../demos/boot-slots';
import { Points, ProductPage, Section, Today } from '../product';
import { afterCut, phaseAt, phases } from '../update';

/** An update from left to right. The reader cuts the power anywhere, and sees what starts. */
function PullThePlug() {
  const [at, setAt] = useState(38);
  const [cut, setCut] = useState(false);
  const phase = phaseAt(at);
  const result = afterCut(at);
  const written = Math.min(100, Math.round((at / phases[1].from) * 100));
  const starts = cut ? result.slot : at < phases[2].from ? 'A' : 'B';
  const slotB = cut && result.slot === 'A' && at >= phases[2].from ? 'refused' : phase.slotB;
  return (
    <div className="au-dark au-plug" data-cut={cut || undefined}>
      <p className="au-dark-title">
        <span>{cut ? 'The power is back' : phase.name}</span>
      </p>
      <div className="au-plug-slots">
        <div data-on={starts === 'A' || undefined}>
          <strong>Slot A</strong>
          <span>Version 1</span>
          <em>{starts === 'A' ? (cut ? 'starts' : 'runs') : 'kept, complete'}</em>
          <i style={{ width: '100%' }} />
        </div>
        <div data-on={starts === 'B' || undefined}>
          <strong>Slot B</strong>
          <span>Version 2</span>
          <em>{starts === 'B' ? (cut ? 'starts' : 'runs') : written < 100 ? `${written} % written` : slotB}</em>
          <i style={{ width: `${written}%` }} />
        </div>
      </div>
      <label htmlFor="au-moment">Drag through the update</label>
      <input
        id="au-moment"
        type="range"
        min="0"
        max="100"
        value={at}
        aria-valuetext={phase.name}
        onChange={(event) => {
          setAt(event.target.valueAsNumber);
          setCut(false);
        }}
      />
      <ol aria-hidden="true">
        {phases.map(({ name, short, from }, i) => (
          <li
            key={name}
            data-on={phase.name === name || undefined}
            style={{ width: `${(phases[i + 1]?.from ?? 100) - from}%` }}
          >
            {short}
          </li>
        ))}
      </ol>
      <div className="au-plug-act">
        <button type="button" className="au-button" data-primary onClick={() => setCut(!cut)}>
          {cut ? <RotateCcw /> : <Plug />}
          {cut ? 'Try another moment' : 'Pull the plug'}
        </button>
        <p role="status">{cut ? result.text : phase.text}</p>
      </div>
    </div>
  );
}

export default function Ota() {
  return (
    <ProductPage
      name="Auris OTA"
      headline="Updates that have to prove themselves."
      lead="Nobody will open the case when a new version does not start. So Auris keeps the last good one, and gives each update a single trial. Go on, pull the plug."
      start={['How a trial works', '/docs/ota/trial']}
      hero={<PullThePlug />}
      closing={{
        title: 'Keep a way back.',
        text: 'The bootloader comes with every project that auris creates.',
      }}
    >
      <Section
        title="One trial for each update"
        text="A good version confirms itself after five seconds. One that panics or hangs the whole system does not, and the old one comes back. Play it through."
      >
        <div className="au-figure au-demo">
          <BootSlots />
        </div>
      </Section>

      <Section
        title="Checked before it starts"
        text="The bootloader trusts nothing that it has not looked at, each time the device starts."
      >
        <Points
          points={[
            {
              title: 'Every byte',
              text: 'The SHA-256 has to match the whole program. One flipped bit, and it is refused.',
              url: '/docs/ota/image-format',
            },
            {
              title: 'The right chip',
              text: 'An image for another chip is never started.',
              url: '/docs/ota/slots',
            },
            {
              title: 'Power cuts at every write',
              text: 'A test runs updates on simulated flash, and cuts the power at each write and erase.',
              url: '/docs/ota/trial',
            },
          ]}
        />
      </Section>

      <Section
        title="Room for two"
        text={
          <>
            Both versions lie complete in the flash, so the old one is never touched while the new one is
            written. <Link to="/docs/esp32/memory">The whole map</Link>
          </>
        }
      >
        <div className="au-flash-map">
          {[
            ['Bootloader', '60 KiB', 1],
            ['Slot choice', '8 KiB', 1],
            ['Slot A', '896 KiB', 5],
            ['Slot B', '896 KiB', 5],
            ['Crash records', '64 KiB', 1],
          ].map(([name, size, grow]) => (
            <div key={name} style={{ flexGrow: grow }} data-slot={grow === 5 || undefined}>
              <strong>{name}</strong>
              <span>{size}</span>
            </div>
          ))}
        </div>
        <p className="faint -mt-6">The main parts of the first 2 MiB, not to scale.</p>
      </Section>

      <Today
        works={[
          'Two slots, one trial, and the way back, shown on the ESP32',
          'A damaged image is refused',
          'Images written over serial. auris flash always writes slot A',
        ]}
        planned={[
          'Updates from a phone, over Bluetooth, that go on after a break',
          'Signed images',
          'After version 0.1: updates over Wi-Fi, and in stages to many devices',
        ]}
      />
    </ProductPage>
  );
}
