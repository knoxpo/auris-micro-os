import { Check, Plug, RotateCcw, Unplug, Zap } from 'lucide-react';
import { type CSSProperties, useState } from 'react';
import { Link } from 'react-router';
import { Points, ProductPage, Section, Today } from '@/components/product';
import { afterCut, outcomes, path, phaseAt, phases } from '@/lib/update';

const blocks = Array.from({ length: 40 }, (_, i) => i);

/** The two halves of the flash, drawn in blocks. The reader cuts the power at any moment. */
function PullThePlug() {
  const [at, setAt] = useState(34);
  const [power, setPower] = useState<'on' | 'off' | 'back'>('on');
  const phase = phaseAt(at);
  const result = afterCut(at);
  const written = Math.min(100, Math.round((at / phases[1].from) * 100));
  const runs = power === 'back' ? result.slot : at < phases[2].from ? 'A' : 'B';
  const failed = power === 'back' && result.slot === 'A' && at >= phases[2].from;
  const move = (to: number) => {
    setAt(to);
    setPower('on');
  };
  const slots = [
    { slot: 'A', version: 1, filled: 100, note: 'kept, complete' },
    { slot: 'B', version: 2, filled: written, note: failed ? 'refused' : written < 100 ? `${written} % written` : phase.slotB },
  ];
  return (
    <div className="au-dark au-plug" data-power={power}>
      <p className="au-dark-title">
        <span>{power === 'on' ? phase.name : power === 'off' ? 'No power' : 'The power is back'}</span>
        <span className="au-plug-power">
          <Zap aria-hidden="true" /> {power === 'off' ? 'Off' : 'On'}
        </span>
      </p>
      <div className="au-plug-slots" data-runs={power === 'off' ? undefined : runs}>
        <p>Bootloader</p>
        {slots.map(({ slot, version, filled, note }) => {
          const on = power !== 'off' && runs === slot;
          return (
            <div key={slot} data-on={on || undefined} data-refused={(slot === 'B' && failed) || undefined}>
              <span className="au-plug-name">
                <strong>Slot {slot}</strong>
                Version {version}
              </span>
              <span className="au-plug-blocks" aria-hidden="true">
                {blocks.map((block) => (
                  <i key={block} data-full={block < (filled / 100) * blocks.length || undefined} />
                ))}
              </span>
              <em>{on ? 'runs' : note}</em>
            </div>
          );
        })}
      </div>
      <div className="au-plug-time" style={{ '--au-at': `${at}%` } as CSSProperties}>
        <input
          type="range"
          min="0"
          max="100"
          value={at}
          aria-label="Moment of the update"
          aria-valuetext={phase.name}
          onChange={(event) => move(event.target.valueAsNumber)}
        />
        <ol>
          {phases.map(({ name, short, from }, i) => {
            const width = (phases[i + 1]?.from ?? 100) - from;
            return (
              <li key={name} data-on={phase.name === name || undefined} style={{ width: `${width}%` }}>
                <button type="button" onClick={() => move(from + Math.round(width / 2))} aria-label={name}>
                  {short}
                </button>
              </li>
            );
          })}
        </ol>
      </div>
      <div className="au-plug-act">
        <button
          type="button"
          className="au-button"
          data-primary
          onClick={() => setPower(power === 'on' ? 'off' : power === 'off' ? 'back' : 'on')}
        >
          {power === 'on' ? <Unplug /> : power === 'off' ? <Plug /> : <RotateCcw />}
          {power === 'on' ? 'Pull the plug' : power === 'off' ? 'Plug it back in' : 'Try another moment'}
        </button>
        <p role="status">
          {power === 'on' ? phase.text : power === 'off' ? 'Everything stops, in the middle of it.' : result.text}
        </p>
      </div>
    </div>
  );
}

/** The whole way of an update, with what each part can do today. */
function Path() {
  const [chosen, setChosen] = useState(2);
  const stop = path[chosen];
  return (
    <div className="au-path">
      <ol>
        {path.map(({ name, state }, i) => (
          <li key={name} data-state={state}>
            <button type="button" aria-pressed={i === chosen} onClick={() => setChosen(i)}>
              <i aria-hidden="true">{state === 'Works' ? <Check /> : i + 1}</i>
              <strong>{name}</strong>
              <span>{state}</span>
            </button>
          </li>
        ))}
      </ol>
      <p role="status">
        <strong>{stop.name}.</strong> {stop.text}
      </p>
    </div>
  );
}

/** What the trial makes of a new version. */
function Trial() {
  const [chosen, setChosen] = useState(1);
  const outcome = outcomes[chosen];
  return (
    <div className="au-trial">
      <div role="group" aria-label="What version 2 does">
        {outcomes.map(({ name, text }, i) => (
          <button key={name} type="button" aria-pressed={i === chosen} onClick={() => setChosen(i)}>
            <strong>{name}</strong>
            <span>{text}</span>
          </button>
        ))}
      </div>
      <div className="au-dark" role="status">
        <p className="au-dark-title">
          <span>What happens</span>
        </p>
        <ol>
          {outcome.steps.map((step) => (
            <li key={step}>{step}</li>
          ))}
        </ol>
        <p className="au-trial-end" data-good={outcome.runs === 2 || undefined}>
          <span>In the end</span>
          <strong>Version {outcome.runs} runs</strong>
        </p>
        {outcome.note && <p className="faint">{outcome.note}</p>}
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
        title="From your computer to a confirmed version"
        text="By cable, the whole way works today, signature included. The way by radio is still to come."
      >
        <Path />
      </Section>

      <Section
        title="One trial for each update"
        text={
          <>
            The new version has five seconds to show that it works. Choose what it does with them.{' '}
            <Link to="/docs/ota/trial">All the rules</Link>
          </>
        }
      >
        <Trial />
      </Section>

      <Section
        title="Three ways in"
        text="Whatever brings the update, the same two slots and the same trial receive it."
      >
        <ul className="au-panels" data-count="3">
          {[
            ['Works', 'By cable', 'auris flash writes slot A over serial. It is how you work at your desk. auris ota install sends a signed update to a program that runs.'],
            ['Planned for version 0.1', 'From a phone', 'Over Bluetooth, and it goes on where it stopped when the connection breaks. The goal is under 4 minutes for a full 704 KiB.'],
            ['Planned after version 0.1', 'Over Wi-Fi', 'Without a phone near by, and in stages: a few devices first, then the rest.'],
          ].map(([state, name, text]) => (
            <li key={name} className="au-prose">
              <span className="au-chip" data-on={state === 'Works' || undefined}>
                {state}
              </span>
              <h3>{name}</h3>
              <p>{text}</p>
            </li>
          ))}
        </ul>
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
            written. <Link to="/docs/boards/espressif/esp32-devkit-v1/memory">The whole map</Link>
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
          'Two slots, one trial, and the way back, shown on the first board',
          'A damaged image is refused',
          'Images written over serial. auris flash always writes slot A',
          'Signed updates by cable that go on after a break, in Micro and Lite',
          'With the supervisor, a new version that confirms itself only when its own checks are good',
          'A bootloader that takes a program by cable when no slot has a whole one',
          'Signed start in Micro: a switch that lets the bootloader start only your own programs',
        ]}
        planned={[
          'Updates from a phone, over Bluetooth, that go on after a break',
          'Secure boot of the chip itself. It needs a second board to test',
          'A cut of the real power at each single step. Six cuts at four stages passed on the board',
          'After version 0.1: updates over Wi-Fi, and in stages to many devices',
        ]}
      />
    </ProductPage>
  );
}
