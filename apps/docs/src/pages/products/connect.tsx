import { Smartphone } from 'lucide-react';
import { useState } from 'react';
import { Link } from 'react-router';
import { FlowTabs, FlowView } from './flow-view';
import {
  bluetooth,
  cellular,
  classic,
  lora,
  threadNetwork,
  wifiByAccessPoint,
  wifiByPhone,
  zigbee,
} from '@/data/flows';
import { beginLink, comeBack, fromDevice, fromPhone, leave } from '@/lib/link';
import { Points, ProductPage, Section, Today } from '@/components/product';

interface Radio {
  name: string;
  id: string;
  ring: number;
  state: string;
  text: string;
  hardware: string;
}

/** The radios, by how far they reach. `ring` is a place in `rings`. */
const rings = ['A room', 'A house', 'Kilometres', 'Mobile network'];
const radios: Radio[] = [
  {
    name: 'Bluetooth LE',
    id: 'bluetooth',
    ring: 0,
    state: 'An example works, the rest is for version 0.1',
    text: 'Set up, watch, control and update a device from a phone, with little power.',
    hardware: 'Built into many chips',
  },
  {
    name: 'Classic Bluetooth',
    id: 'classic',
    ring: 0,
    state: 'After version 0.1, first as a proof',
    text: 'A steady stream to a computer or an Android phone.',
    hardware: 'Built into some chips',
  },
  {
    name: 'Wi-Fi',
    id: 'wifi',
    ring: 1,
    state: 'After version 0.1',
    text: 'Into the home network, and from there to the internet.',
    hardware: 'Built into some chips',
  },
  {
    name: 'Zigbee and Thread',
    id: 'far',
    ring: 1,
    state: 'After version 0.1',
    text: 'Many small devices that pass messages on for each other.',
    hardware: 'Built into some chips. Others need a second radio',
  },
  {
    name: 'LoRa',
    id: 'far',
    ring: 2,
    state: 'After version 0.1',
    text: 'A few bytes over a long way, from a battery.',
    hardware: 'Most boards need a LoRa module',
  },
  {
    name: 'GSM and cellular',
    id: 'far',
    ring: 3,
    state: 'After version 0.1',
    text: 'For places without any other network. It needs a SIM card.',
    hardware: 'Most boards need a modem',
  },
];

/** The device in the middle, and how far each radio carries. */
function Reach() {
  const [chosen, setChosen] = useState(0);
  const radio = radios[chosen];
  const radius = (ring: number) => 62 + ring * 47;
  return (
    <div className="au-dark au-reach">
      <p className="au-dark-title">
        <span>Choose a way</span>
      </p>
      <svg viewBox="0 0 440 224" role="img" aria-label={`${radio.name} reaches: ${rings[radio.ring]}.`}>
        {rings
          .map((name, ring) => (
            <g key={name} data-on={ring === radio.ring || undefined} data-in={ring < radio.ring || undefined}>
              <path d={`M${220 - radius(ring)} 222a${radius(ring)} ${radius(ring)} 0 0 1 ${2 * radius(ring)} 0`} />
              <text x="220" y={222 - radius(ring) + 18} textAnchor="middle">
                {name}
              </text>
            </g>
          ))
          .reverse()}
        <rect x="196" y="190" width="48" height="34" rx="7" className="chip" />
        <rect x="211" y="201" width="18" height="12" rx="3" className="core" />
      </svg>
      <div className="au-choices" role="group" aria-label="Radios">
        {radios.map(({ name }, i) => (
          <button key={name} type="button" aria-pressed={i === chosen} onClick={() => setChosen(i)}>
            {name}
          </button>
        ))}
      </div>
      <div className="au-reach-text" role="status">
        <p>
          <strong>{radio.text}</strong>
        </p>
        <p>
          {radio.hardware}. {radio.state}.{' '}
          <a href={`#${radio.id}`}>See the steps</a>
        </p>
      </div>
      <p className="faint">How far a radio really carries depends on walls, antennas and power.</p>
    </div>
  );
}

/** One state on two sides. The reader breaks the connection and sees what each side knows. */
function Tracking() {
  const [link, setLink] = useState(beginLink);
  const old = link.phone.version !== link.device.version;
  return (
    <div className="au-dark au-tracking" data-near={link.near || undefined}>
      <div className="au-tracking-sides">
        <div>
          <p className="au-dark-title">
            <span>Device</span>
            <span>version {link.device.version}</span>
          </p>
          <strong data-on={link.device.on || undefined}>Pump {link.device.on ? 'on' : 'off'}</strong>
          <p>{link.lease ? 'The phone answers for it' : link.device.on ? 'Switched on at the device' : 'At rest'}</p>
          <button type="button" className="au-button" onClick={() => setLink(fromDevice)}>
            Press the button
          </button>
        </div>
        <p className="au-tracking-line">
          <i />
          <span>{link.near ? 'Connected' : 'Looking'}</span>
          <i />
        </p>
        <div data-old={old || undefined}>
          <p className="au-dark-title">
            <span>Phone</span>
            <span>version {link.phone.version}</span>
          </p>
          <strong data-on={link.phone.on || undefined}>Pump {link.phone.on ? 'on' : 'off'}</strong>
          <p>{link.near ? 'Up to date' : 'Last known, may be old'}</p>
          <button type="button" className="au-button" disabled={!link.near} onClick={() => setLink(fromPhone)}>
            Switch in the app
          </button>
        </div>
      </div>
      <div className="au-tracking-log">
        <button
          type="button"
          className="au-button"
          data-primary
          onClick={() => setLink(link.near ? leave : comeBack)}
        >
          {link.near ? 'Walk away with the phone' : 'Come back'}
        </button>
        <ol aria-live="polite">
          {link.log.map(({ id, text }) => (
            <li key={id}>{text}</li>
          ))}
        </ol>
      </div>
    </div>
  );
}

type State = 'Works' | 'Builds' | 'Partly' | 'Planned';
/* Items 2.1 to 2.5 and M6 of docs/roadmap.md, with their states there. */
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
    state: 'Works',
    text: 'It runs on the hardware layer and the kernel of Auris, without esp-hal.',
    url: '/docs/connect/radio-copy',
  },
  {
    name: 'Radio start',
    state: 'Works',
    text: 'The controller starts on the first board in about a quarter of a second.',
    url: '/docs/connect/measured',
  },
  {
    name: 'Packets',
    state: 'Works',
    text: 'The Bluetooth host talks to the controller.',
    url: '/docs/connect/host',
  },
  {
    name: 'First connection',
    state: 'Works',
    text: 'An iPhone found the example, and one connection held for an hour.',
    url: '/docs/connect/first-connection',
  },
  {
    name: 'Pairing',
    state: 'Partly',
    text: 'An iPhone has paired with the example. With a test app, one also proved the code on the label, and came back with its stored key. Permissions for a second phone were not tried with a real one.',
    url: '/docs/connect/first-connection',
  },
];

/** The way from the device to the phone, and how far it is done. */
function Route() {
  const [chosen, setChosen] = useState(5);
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
                : 'Shown on the first board. This key is from your browser.'}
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
      headline="Six ways to reach a device."
      lead="Find it, know it, pair it, and keep track of it. Auris Connect is meant to do that the same careful way over each radio, beginning with Bluetooth LE. An iPhone has paired with an example. The rest of this page is the plan, and how far it is."
      chip="In development"
      start={['See what exists', '/docs/connect']}
      hero={<Reach />}
      closing={{
        title: 'Follow it from the start.',
        text: 'The work is in the open, with a test behind each step that counts as done.',
      }}
    >
      <Section
        id="bluetooth"
        chip="Planned for version 0.1"
        title="Bluetooth LE: from first sight to trust"
        text="Pairing happens once. After that, the phone and the device find each other by themselves. Go through the steps."
      >
        <FlowView flow={bluetooth} />
      </Section>

      <Section
        chip="Planned for version 0.1"
        title="Always know what is true"
        text="Connections break. The device keeps the state and counts each change, so both sides know which one is newer. And a phone that has left cannot keep a pump running. Try it."
      >
        <Tracking />
      </Section>

      <Section
        id="classic"
        chip="Planned after version 0.1"
        title="Classic Bluetooth: a line that stays open"
        text="LE is made for short messages. Classic is made for a stream. A proof comes first, to show that both fit on one device."
      >
        <FlowView flow={classic} />
        <div className="au-panels" data-count="2">
          <div className="au-prose">
            <h3>Take Bluetooth LE</h3>
            <p>
              For an app on iPhone or Android, for a battery, and for a device that says something now and then.
            </p>
          </div>
          <div className="au-prose">
            <h3>Take Classic</h3>
            <p>
              For a computer, an Android phone, or a tool that expects a serial port. Apps on an iPhone cannot
              open such a line without Apple's accessory programme.
            </p>
          </div>
        </div>
      </Section>

      <Section
        id="wifi"
        chip="Planned after version 0.1"
        title="Wi-Fi: into the home network"
        text="A new device does not know the password. There are two ways to tell it: through a phone that is already paired, or through an access point that the device opens itself."
      >
        <FlowTabs
          flows={[
            { name: 'With the app', flow: wifiByPhone },
            { name: 'With an access point', flow: wifiByAccessPoint },
          ]}
        />
      </Section>

      <Section
        id="far"
        chip="Planned after version 0.1"
        title="Many devices, or a long way"
        text="Few chips have a radio for these, so most boards need a module beside the chip. A kit for such outside radios is on the roadmap too."
      >
        <FlowTabs
          flows={[
            {
              name: 'Zigbee',
              flow: zigbee,
              text: 'For lamps, sensors and switches of many makers around one hub.',
            },
            {
              name: 'Thread',
              flow: threadNetwork,
              text: 'A mesh like Zigbee, in which each device has an IP address.',
            },
            {
              name: 'LoRa',
              flow: lora,
              text: 'For fields, tanks and meters that report a few bytes. Shown with LoRaWAN.',
            },
            {
              name: 'GSM and cellular',
              flow: cellular,
              text: 'For devices on the move. GSM is being switched off in some countries, so LTE-M and NB-IoT matter as well.',
            },
          ]}
        />
      </Section>

      <Section
        title="How far it is"
        text="The route of the first radio, Bluetooth LE, from the chip to the phone."
      >
        <Route />
      </Section>

      <Section
        title="A key is random, or there is none"
        text="A chip can always give numbers that look random. On the first board, they only are while something feeds the generator. So Auris asks first."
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
            Pairing alone takes 112.4 KiB of that. This is the example of the chip's maker with pairing added, built
            only to measure it on the first board. The Bluetooth example of Auris, also with pairing, takes 390.9 KiB.
          </p>
        </div>
      </Section>

      <Section
        title="What is under it"
        text="Some libraries for a radio come from the maker of the chip without source code. Auris keeps a clear line between them and everything else."
      >
        <Points
          points={[
            {
              title: 'Its own copy of the driver',
              text: "The open driver of the chip's maker, changed to stand on the kernel and the hardware layer of Auris.",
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
          'The radio driver starts Bluetooth on the first board',
          'An example that an iPhone finds, connects to and pairs with. One connection held for an hour',
          'Bluetooth in the auris package, for your own program. No release has it yet',
        ]}
        tested={[
          'Stored keys, permissions and reconnecting',
          'A protocol for devices, with Rust and Dart code from one schema',
          'State that stays the same on the device and the phone',
        ]}
        planned={[
          'An app for phones, and an outside review of the pairing',
          'After version 0.1: Classic Bluetooth, Wi-Fi, Zigbee and Thread, LoRa and cellular',
        ]}
      />

      <p className="au-marks-note">
        Bluetooth is a trademark of Bluetooth SIG, Wi-Fi of Wi-Fi Alliance, Zigbee of the Connectivity Standards
        Alliance, Thread of Thread Group, LoRa of Semtech, LoRaWAN of the LoRa Alliance, and GSM of the GSM
        Association. The names only say which technology is meant. Auris is not certified by these owners, and
        they do not support it.
      </p>
    </ProductPage>
  );
}
