import { Smartphone } from 'lucide-react';
import { useState } from 'react';
import { Link } from 'react-router';
import { Points, ProductPage, Section, Today } from '../product';

type State = 'Works' | 'Builds' | 'Partly' | 'Planned';
/* Items 2.1 to 2.5 and M6 of docs/roadmap.md, with the states on phase/2-radio-contract. */
const route: Array<{ name: string; state: State; text: string; url?: string }> = [
  {
    name: 'Address',
    state: 'Works',
    text: 'The device reads the address that the factory gave it, and checks it.',
    url: '/docs/connect/factory-data',
  },
  {
    name: 'Random numbers',
    state: 'Works',
    text: 'For keys. They are refused when nothing makes them random.',
    url: '/docs/connect/random-numbers',
  },
  {
    name: 'Radio driver',
    state: 'Builds',
    text: 'It compiles on the hardware layer and the kernel of Auris, without esp-hal.',
    url: '/docs/connect/radio-copy',
  },
  {
    name: 'Radio start',
    state: 'Partly',
    text: 'The controller has started on the ESP32 and answered commands. That was with an earlier kernel, and has to be shown again with the current one.',
  },
  {
    name: 'Packets',
    state: 'Planned',
    text: 'The Bluetooth host talks to the controller.',
  },
  {
    name: 'First connection',
    state: 'Planned',
    text: 'A phone sees the device, and one connection holds for an hour.',
  },
  {
    name: 'Pairing',
    state: 'Planned',
    text: 'Then come pairing, permissions and reconnecting.',
  },
];

/** The way from the device to the phone, and how far it is done. */
function Route() {
  const [chosen, setChosen] = useState(3);
  const stop = route[chosen];
  return (
    <div className="au-dark au-route">
      <p className="au-dark-title">
        <span>From the device to the phone</span>
      </p>
      <ol>
        {route.map(({ name, state }, i) => (
          <li key={name} data-state={state}>
            <button type="button" aria-pressed={i === chosen} onClick={() => setChosen(i)}>
              <span>{name}</span>
              <span>{state}</span>
            </button>
          </li>
        ))}
        <li className="au-route-end">
          <Smartphone aria-hidden="true" /> Phone
        </li>
      </ol>
      <p role="status">
        <strong>{stop.name}.</strong> {stop.text} {stop.url && <Link to={stop.url}>Read more</Link>}
      </p>
    </div>
  );
}

type Source = 'Off' | 'ADC' | 'Radio';
const sources: Record<Source, string> = {
  Off: 'Nothing feeds the generator',
  ADC: 'Noise from measuring, about 64 µs for a number',
  Radio: 'Noise from the air, less than 1 µs for a number',
};

/** `random::fill` of ports/esp32/chip, which refuses when no noise source is on. */
function KeyMaker() {
  const [source, setSource] = useState<Source>('Off');
  const [key, setKey] = useState<string | null>();
  const make = () =>
    setKey(
      source === 'Off'
        ? null
        : [...crypto.getRandomValues(new Uint8Array(16))]
            .map((byte) => byte.toString(16).padStart(2, '0'))
            .join(' '),
    );
  return (
    <div className="au-key-maker">
      <fieldset>
        <legend>What feeds the generator</legend>
        {(Object.keys(sources) as Source[]).map((name) => (
          <label key={name}>
            <input
              type="radio"
              name="au-source"
              checked={name === source}
              onChange={() => {
                setSource(name);
                setKey(undefined);
              }}
            />
            <span>
              <strong>{name}</strong>
              {sources[name]}
            </span>
          </label>
        ))}
      </fieldset>
      <div className="au-dark">
        <button type="button" className="au-button" data-primary onClick={make}>
          Make a key
        </button>
        <p role="status" data-refused={key === null || undefined}>
          {key === undefined && 'Choose a source, then ask for 16 bytes.'}
          {key === null && (
            <>
              <strong>NoNoise</strong>
              No key. The chip would still give numbers here, but somebody else could work them out.
            </>
          )}
          {key && (
            <>
              <strong>{key}</strong>
              {source === 'Radio'
                ? 'The driver has this answer, but no test on a board covers it yet.'
                : 'Shown on the ESP32. This key is from your browser.'}
            </>
          )}
        </p>
      </div>
    </div>
  );
}

export default function Connect() {
  return (
    <ProductPage
      name="Auris Connect"
      headline="On the way to the phone."
      lead="Auris Connect is the part for connections to phones and other devices, at first over Bluetooth. No connection works yet. This is the route, and how much of it is done."
      chip="In development"
      start={['See what exists', '/docs/connect']}
      hero={<Route />}
      closing={{
        title: 'Follow it from the start.',
        text: 'The work is in the open, with a test behind each step that counts as done.',
      }}
    >
      <Section
        title="A key is random, or there is none"
        text="The ESP32 always gives numbers that look random. They only are while something feeds the generator. So Auris asks first."
      >
        <KeyMaker />
      </Section>

      <Section
        title="Room for it, measured first"
        text={
          <>
            Before any radio work, a test had to show that Bluetooth with pairing leaves enough room.{' '}
            <Link to="/docs/connect/size-test">The size test</Link>
          </>
        }
      >
        <div className="au-room">
          <p>
            <strong>455.6 KiB</strong> of the 504 KiB that were allowed
          </p>
          <div aria-hidden="true">
            <span style={{ width: `${((455.6 - 112.4) / 504) * 100}%` }}>Bluetooth example</span>
            <span style={{ width: `${(112.4 / 504) * 100}%` }}>Pairing</span>
          </div>
          <p className="faint">
            Pairing alone takes 112.4 KiB of that. This is Espressif's example with pairing added, built
            only to measure it. The size of Auris with Bluetooth is not known yet.
          </p>
        </div>
      </Section>

      <Section
        title="What is under it"
        text="Some libraries for the radio of the ESP32 come from Espressif without source code. Auris keeps a clear line between them and everything else."
      >
        <Points
          points={[
            {
              title: 'Its own copy of the driver',
              text: "Espressif's open driver, changed to stand on the kernel and the hardware layer of Auris.",
              url: '/docs/connect/radio-copy',
            },
            {
              title: 'The address, checked',
              text: 'A missing or damaged factory address is reported, never used.',
              url: '/docs/connect/factory-data',
            },
            {
              title: 'Only if you ask for it',
              text: 'A build refuses radio code that your project did not ask for.',
              url: '/docs/cli/optional-code',
            },
          ]}
        />
      </Section>

      <Today
        works={[
          'The factory address and the calibration of the chip',
          'Random numbers that are refused without a noise source',
          'The radio driver compiles for Auris. What it does on the board is still being shown',
          'All of it is on the branch phase/2-radio-contract, not in main yet',
        ]}
        planned={[
          'Any connection to a phone, and pairing',
          'A protocol for devices, with Rust and Dart code from one schema',
          'State that stays the same on the device and the phone',
          'After version 0.1: Wi-Fi, Zigbee and Thread, LoRa and cellular',
        ]}
      />
    </ProductPage>
  );
}
