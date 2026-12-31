import { useState } from 'react';
import { Link } from 'react-router';
import { Snippet } from '../code';
import { Points, ProductPage, Section, Steps, Today } from '../product';
import type { SnippetName } from '../snippets';

const devices: Array<{ name: string; driver: string; wiring: SnippetName; use: SnippetName }> = [
  { name: 'Button', driver: 'auris-gpio-button', wiring: 'buttonWiring', use: 'buttonUse' },
  { name: 'Light', driver: 'auris-gpio-led', wiring: 'lightWiring', use: 'lightUse' },
  { name: 'Distance', driver: 'auris-vl53l0x', wiring: 'distanceWiring', use: 'distanceUse' },
  { name: 'Voltage', driver: 'auris-adc-voltage', wiring: 'voltageWiring', use: 'voltageUse' },
];

/** The same device twice: how it is wired, and how a program uses it. */
function Devices() {
  const [chosen, setChosen] = useState(devices[0]);
  return (
    <div className="au-dark au-devices">
      <p className="au-dark-title">
        <span>Connect a part</span>
        <span>{chosen.driver}</span>
      </p>
      <div className="au-choices" role="group" aria-label="Parts">
        {devices.map((device) => (
          <button
            key={device.name}
            type="button"
            aria-pressed={device === chosen}
            onClick={() => setChosen(device)}
          >
            {device.name}
          </button>
        ))}
      </div>
      <div role="status">
        <Snippet name={chosen.wiring} title="The board file: how it is wired" />
        <Snippet name={chosen.use} title="The program: what you do with it" />
      </div>
    </div>
  );
}

export default function Drivers() {
  return (
    <ProductPage
      name="Auris Drivers"
      headline="Name the part, not the pin."
      lead="A driver knows how to talk to one part. The board file says where the part is wired, and your program gets a device with a name."
      start={['Read about drivers', '/docs/drivers']}
      hero={<Devices />}
      closing={{
        title: 'Start with a button.',
        text: 'Four lines in the board file, and your program knows its name.',
      }}
    >
      <Section
        title="Each knows only its own side"
        text="So you can move a part to another pin without touching the program, and use a driver on another chip without touching the driver."
      >
        <dl className="au-panels au-facts" data-count="3">
          {[
            ['The board file', 'knows the pins: which part is where, and which driver it needs. The build checks it.'],
            ['The driver', 'knows the part. It names no chip, no pin and no kernel, only the common traits of embedded-hal.'],
            ['Your program', 'knows the name. A device that is not in the board file does not compile.'],
          ].map(([name, text]) => (
            <div key={name}>
              <dt>{name}</dt>
              <dd>{text}</dd>
            </div>
          ))}
        </dl>
      </Section>

      <Section
        title="What there is to begin with"
        text="They pass their tests with simulated parts. None has met a real part yet, so nobody has measured how exact a distance or a voltage is. PWM, pulses, 1-Wire, SPI and serial lines pass their tests on the ESP32 with nothing connected."
      >
        <Points
          points={[
            {
              title: 'Button',
              text: 'Pressed, held for long, or let go. A contact that bounces counts once.',
              url: '/docs/sdk/devices#buttons',
            },
            {
              title: 'Light, and a stand-in',
              text: 'On or off, and off from the start. The second driver is a light that stands for a pump or a valve on a test bench.',
              url: '/docs/sdk/devices#lights',
            },
            {
              title: 'Distance',
              text: 'The sensor VL53L0X on an I2C bus. You get a distance or a reason, never a number that stands for nothing.',
              url: '/docs/sdk/devices#a-distance',
            },
            {
              title: 'Voltage',
              text: 'Also behind two resistors, and with a calibration for your own board if you want one.',
              url: '/docs/sdk/devices#a-voltage',
            },
            {
              title: 'Temperature',
              text: 'The sensor DS18B20 on a 1-Wire bus, alone or one of several.',
              url: '/docs/sdk/devices#a-temperature',
            },
            {
              title: 'PWM',
              text: 'A pin that is on for a part of the time, for a fan, a servo or the brightness of a light.',
              url: '/docs/sdk/devices#pwm',
            },
            {
              title: 'Pulses',
              text: 'How long a pin is high and low, measured by the hardware. Lost pulses are an error.',
              url: '/docs/sdk/devices#pulses',
            },
            {
              title: 'Any other I2C device',
              text: 'Your program gets the bus and the address, for a driver that takes the I2C trait of embedded-hal 1.0.',
              url: '/docs/sdk/devices#any-other-device-on-a-bus',
            },
            {
              title: 'One of your own',
              text: 'The rules that each driver keeps to, shown with the smallest one.',
              url: '/docs/drivers/inside',
            },
          ]}
        />
      </Section>

      <Section
        title="Small enough to read"
        text={
          <>
            This is how the driver of a light switches it. It uses no heap and no unsafe code, and any pin
            will do. That is also why it can be tested without a board.{' '}
            <Link to="/docs/drivers/inside">How a driver is made</Link>
          </>
        }
      >
        <Snippet name="led" title="drivers/gpio-led/src/lib.rs" />
      </Section>

      <Section
        title="Where drivers are going"
        text={
          <>
            Most drivers come with Auris. A driver can also be a package that a project adds.{' '}
            <Link to="/packages">About packages</Link>
          </>
        }
      >
        <Steps
          steps={[
            {
              state: 'Works',
              title: 'Tested without parts',
              text: 'Simulated parts bounce, get stuck, fall silent and answer late.',
            },
            {
              state: 'Partly',
              title: 'Tested with real parts',
              text: 'A test bench with seven devices. Its program is written, and the parts are still to come.',
            },
            {
              state: 'Works',
              title: 'Installed as packages',
              text: 'One driver in Rust and one in C pass on the board as packages, with simulated sensors.',
            },
          ]}
        />
      </Section>

      <Today
        works={[
          'Devices by their name, from a board file that the build checks',
          'Drivers for a button, a light, a stand-in for a pump, a distance, a temperature and a voltage, with simulated parts',
          'Several devices on one I2C bus, also from different threads',
          'A program links only the drivers that its board file names',
          'A driver from a package that the project has added, also one written in C. Tried with simulated parts',
          'A button that wakes a sleeping device',
        ]}
        planned={[
          'Any driver with a real part',
          'Drivers for colour lights and strips, and for temperature, humidity and distance as kinds of device',
          'Drivers that you can install from the official marketplace. None is published yet',
        ]}
      />
    </ProductPage>
  );
}
