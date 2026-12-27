/*
 * How a device gets connected over each radio. All of this is the plan of M6 and M9 in
 * docs/roadmap.md, told with how these radios work in general. Only the example
 * `bluetooth` runs so far: a phone finds it, connects and pairs, without comparing a number.
 */
export type Party = 'device' | 'phone' | 'computer' | 'router' | 'hub' | 'mesh' | 'gateway' | 'tower' | 'server';

export interface Step {
  title: string;
  /** Places in `parties`. */
  from: number;
  to: number;
  /** The message goes both ways. */
  both?: boolean;
  message: string;
  text: string;
  wrong: string;
}
export interface Flow {
  parties: Array<[kind: Party, name: string]>;
  steps: Step[];
}

export const bluetooth: Flow = {
  parties: [
    ['device', 'Device'],
    ['phone', 'Phone app'],
  ],
  steps: [
    {
      title: 'Find',
      from: 0,
      to: 1,
      message: 'I am here',
      text: 'The device calls out in short bursts. The app shows the Auris devices that are near, so nobody types an address.',
      wrong: 'Nobody answers: the device calls less often and saves power.',
    },
    {
      title: 'Identify',
      from: 1,
      to: 0,
      both: true,
      message: 'What are you?',
      text: 'The app learns the kind of device, its name, its version, and whether it has an owner. Before pairing, it learns no more than that.',
      wrong: 'The app does not know this kind of device: it says so, and does not connect.',
    },
    {
      title: 'Pair',
      from: 0,
      to: 1,
      both: true,
      message: 'Same number?',
      text: 'Both sides make a shared key. The user compares a number, or presses a button on a device without a display. From here on, everything is encrypted.',
      wrong: 'The numbers differ: pairing stops, and no key is kept.',
    },
    {
      title: 'Allow',
      from: 1,
      to: 0,
      message: 'I am the owner',
      text: 'The first phone owns the device. The owner decides who else may look, and who may control.',
      wrong: 'A phone that is not paired is refused.',
    },
    {
      title: 'Talk',
      from: 0,
      to: 1,
      both: true,
      message: 'Pump: on',
      text: 'The app asks, and the device answers with its new state. The code for both sides comes from one description, in Rust for the device and in Dart for the app.',
      wrong: 'A message that does not fit the description is refused.',
    },
    {
      title: 'Come back',
      from: 0,
      to: 1,
      both: true,
      message: 'I know you',
      text: 'Both sides kept the key. When the phone is near again, they connect without a question, and the app gets the present state.',
      wrong: 'The device was reset and lost the key: the app offers to pair again.',
    },
  ],
};

export const classic: Flow = {
  parties: [
    ['device', 'Device'],
    ['computer', 'Computer'],
  ],
  steps: [
    {
      title: 'Show up',
      from: 0,
      to: 1,
      message: 'Auris pump',
      text: 'Somebody presses a button, and the device can be found for a short time. The computer lists it by name.',
      wrong: 'The time is over: the device can no longer be found, until the next press.',
    },
    {
      title: 'Pair',
      from: 1,
      to: 0,
      both: true,
      message: 'Same number?',
      text: 'The user compares a number on both sides, as with Bluetooth LE. The two keep a shared key.',
      wrong: 'The numbers differ: no key is kept.',
    },
    {
      title: 'Open a line',
      from: 1,
      to: 0,
      message: 'Serial port',
      text: 'The computer opens a channel that acts like a serial cable. Programs that know serial ports can use it as they are.',
      wrong: 'The channel is in use: the second computer has to wait.',
    },
    {
      title: 'Stream',
      from: 0,
      to: 1,
      message: 'Samples, logs',
      text: 'Data flows without a break, such as measurements or a long log. The radio stays on for that, so it needs more power than LE.',
      wrong: 'The computer is too slow: the device holds back, and counts what it had to drop.',
    },
  ],
};

export const wifiByPhone: Flow = {
  parties: [
    ['device', 'Device'],
    ['phone', 'Phone app'],
    ['router', 'Router'],
  ],
  steps: [
    {
      title: 'Start from Bluetooth',
      from: 1,
      to: 0,
      both: true,
      message: 'Already paired',
      text: 'The phone and the device are paired, so there is a safe line between them. The phone stays in its own network.',
      wrong: 'Not paired yet: the app does that first.',
    },
    {
      title: 'Choose',
      from: 0,
      to: 1,
      message: 'Networks here',
      text: 'The device lists the networks that it can hear itself. What it cannot reach is not offered.',
      wrong: 'The network is missing: the device is too far away, or the router only uses 5 GHz, which many small chips cannot hear.',
    },
    {
      title: 'Hand over',
      from: 1,
      to: 0,
      message: 'Password',
      text: 'The password goes over the encrypted line and is kept on the device. It never shows up in a log.',
      wrong: 'The line breaks: nothing is stored, and the app asks again.',
    },
    {
      title: 'Join',
      from: 0,
      to: 2,
      message: 'Let me in',
      text: 'The device joins the network, while Bluetooth stays open.',
      wrong: 'A wrong password: the app hears it over Bluetooth at once, and the user can correct it.',
    },
    {
      title: 'Confirm',
      from: 0,
      to: 1,
      message: 'Online',
      text: 'The app shows that the device is online. Bluetooth stays as a way in, for the day the router is replaced.',
      wrong: 'The network drops later: the device tries again, with longer and longer breaks.',
    },
  ],
};

export const wifiByAccessPoint: Flow = {
  parties: [
    ['device', 'Device'],
    ['phone', 'Any phone'],
    ['router', 'Router'],
  ],
  steps: [
    {
      title: 'Open',
      from: 0,
      to: 1,
      message: 'Auris-4F2A',
      text: 'A device without a network opens one of its own. Its password is on the label.',
      wrong: 'Nobody joins: after a while it closes, until somebody presses the button.',
    },
    {
      title: 'Join the device',
      from: 1,
      to: 0,
      message: 'Setup page',
      text: 'The user joins this network, and a page opens in the browser. No app is needed.',
      wrong: 'The page does not open by itself: its address is on the label too.',
    },
    {
      title: 'Choose',
      from: 0,
      to: 1,
      message: 'Networks here',
      text: 'The page lists the networks that the device can hear.',
      wrong: 'The network is hidden: its name can be typed.',
    },
    {
      title: 'Hand over',
      from: 1,
      to: 0,
      message: 'Password',
      text: 'The password of the home network goes to the device, inside the encrypted network of the device.',
      wrong: 'Left halfway: nothing is stored.',
    },
    {
      title: 'Try',
      from: 0,
      to: 2,
      message: 'Let me in',
      text: 'The device tries the home network and keeps its own one open, so the page can show what happened.',
      wrong: 'A wrong password: the page says so, and the user tries again.',
    },
    {
      title: 'Finish',
      from: 2,
      to: 0,
      message: 'Welcome',
      text: 'It worked, so the device closes its own network. The phone goes back to the home network and finds the device there.',
      wrong: 'The router is replaced one day: a long press on the button opens the setup again.',
    },
  ],
};

export const zigbee: Flow = {
  parties: [
    ['device', 'Device'],
    ['hub', 'Hub'],
    ['mesh', 'Neighbours'],
  ],
  steps: [
    {
      title: 'Open the network',
      from: 1,
      to: 0,
      message: 'Joining is open',
      text: 'The user opens the network at the hub, for a short time.',
      wrong: 'The time is over: nobody can join until it is opened again.',
    },
    {
      title: 'Join',
      from: 0,
      to: 1,
      message: 'May I?',
      text: 'The device proves with the code on its label that it is the right one.',
      wrong: 'A wrong code: the hub refuses it.',
    },
    {
      title: 'Get the key',
      from: 1,
      to: 0,
      message: 'Network key',
      text: 'The hub sends the key of the network, locked with that code.',
      wrong: 'The key does not arrive: the device starts again.',
    },
    {
      title: 'Describe',
      from: 0,
      to: 1,
      message: 'I am a pump',
      text: 'The device says what it can do in the words of the Zigbee standard, so hubs of other makers can understand it.',
      wrong: 'The hub does not know this kind: it shows only the parts that it knows.',
    },
    {
      title: 'Pass it on',
      from: 0,
      to: 2,
      both: true,
      message: 'For the hub',
      text: 'Devices with mains power pass messages on, so a far device needs no direct line to the hub.',
      wrong: 'A neighbour is switched off: the messages take another way.',
    },
  ],
};

export const threadNetwork: Flow = {
  parties: [
    ['device', 'Device'],
    ['phone', 'Phone app'],
    ['router', 'Border router'],
  ],
  steps: [
    {
      title: 'Pair',
      from: 1,
      to: 0,
      both: true,
      message: 'Over Bluetooth',
      text: 'The phone finds the device over Bluetooth, as always.',
      wrong: 'Not near enough: Thread itself cannot help before the device has joined.',
    },
    {
      title: 'Hand over',
      from: 1,
      to: 0,
      message: 'Network key',
      text: 'The phone gives the device the name and the key of the Thread network.',
      wrong: 'There is no Thread network: the app says that a border router is missing.',
    },
    {
      title: 'Join',
      from: 0,
      to: 2,
      message: 'Let me in',
      text: 'The device joins, and finds its way through the devices around it.',
      wrong: 'No neighbour is in reach: it goes on looking.',
    },
    {
      title: 'Get an address',
      from: 2,
      to: 0,
      message: 'IP address',
      text: 'Each device has an IP address of its own. The border router links it to the home network.',
      wrong: 'The border router fails: another one can take over, if there is one.',
    },
  ],
};

export const lora: Flow = {
  parties: [
    ['device', 'Device'],
    ['gateway', 'Gateway'],
    ['server', 'Server'],
  ],
  steps: [
    {
      title: 'Register',
      from: 2,
      to: 0,
      message: 'Keys',
      text: 'The device gets its identity and its keys once, when it is made or set up. The server knows them too.',
      wrong: 'An unknown device: the server ignores it.',
    },
    {
      title: 'Join',
      from: 0,
      to: 2,
      message: 'Hello',
      text: 'The device calls. Every gateway in reach passes the call on to the server, which answers.',
      wrong: 'No answer: the device tries again later, more slowly and so with more reach.',
    },
    {
      title: 'Send',
      from: 0,
      to: 1,
      message: 'A few bytes',
      text: 'A level, a temperature, an alarm. Then the radio sleeps. No connection stays open.',
      wrong: 'A message is lost: only important ones are repeated, because air time is limited by law in many places.',
    },
    {
      title: 'Listen',
      from: 1,
      to: 0,
      message: 'Your orders',
      text: 'The device listens for a moment after it has sent. That is when it can be reached.',
      wrong: 'An order comes later: it waits for the next message of the device.',
    },
  ],
};

export const cellular: Flow = {
  parties: [
    ['device', 'Device'],
    ['tower', 'Network'],
    ['server', 'Server'],
  ],
  steps: [
    {
      title: 'Wake the modem',
      from: 0,
      to: 1,
      message: 'Any network?',
      text: 'The device switches on its modem, which looks for a network that its SIM card may use.',
      wrong: 'No network: the modem goes off again, and the data waits on the device.',
    },
    {
      title: 'Sign in',
      from: 1,
      to: 0,
      both: true,
      message: 'SIM card',
      text: 'The SIM card proves who the device is. The network gives it a data line.',
      wrong: 'The card is blocked or used up: the device reports the reason.',
    },
    {
      title: 'Connect',
      from: 0,
      to: 2,
      both: true,
      message: 'Encrypted line',
      text: 'The device calls its server and checks that it is the right one.',
      wrong: 'A wrong certificate: the device sends nothing.',
    },
    {
      title: 'Send and sleep',
      from: 0,
      to: 2,
      message: 'What was kept',
      text: 'It sends what has come together, takes new orders and switches the modem off, because that is what uses the battery.',
      wrong: 'The line breaks: what was not confirmed is sent again.',
    },
  ],
};
