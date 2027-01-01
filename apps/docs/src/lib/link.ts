/*
 * Two sides that keep one state, as planned for Auris Connect: state sync with control leases, C4 in
 * docs/roadmap.md. The device holds the truth. A phone may control only as long as its lease lasts.
 */
export interface Side {
  on: boolean;
  /** Counts the changes. The higher number is the newer state. */
  version: number;
}
export interface Link {
  near: boolean;
  device: Side;
  /** What the app shows. It is old while the phone is away. */
  phone: Side;
  /** The phone has switched the pump on and answers for it. */
  lease: boolean;
  log: Array<{ id: number; text: string }>;
}

const note = (link: Link, ...texts: string[]): Link => {
  const last = link.log[0]?.id ?? 0;
  return {
    ...link,
    log: [...texts.map((text, i) => ({ id: last + i + 1, text })).reverse(), ...link.log].slice(0, 5),
  };
};

export const beginLink = (): Link => ({
  near: true,
  device: { on: false, version: 1 },
  phone: { on: false, version: 1 },
  lease: false,
  log: [{ id: 1, text: 'Connected. Both sides have version 1.' }],
});

/** The switch in the app. Without a connection it does nothing. */
export function fromPhone(link: Link): Link {
  if (!link.near) return link;
  const side = { on: !link.device.on, version: link.device.version + 1 };
  return note(
    { ...link, device: side, phone: side, lease: side.on },
    `Phone: pump ${side.on ? 'on' : 'off'}. Confirmed as version ${side.version}.`,
  );
}

/** The button on the device. It works with and without a phone. */
export function fromDevice(link: Link): Link {
  const side = { on: !link.device.on, version: link.device.version + 1 };
  return note(
    { ...link, device: side, phone: link.near ? side : link.phone, lease: false },
    `Button: pump ${side.on ? 'on' : 'off'}, version ${side.version}. ${link.near ? 'The phone is told.' : 'The phone does not know yet.'}`,
  );
}

export function leave(link: Link): Link {
  if (!link.near) return link;
  const away = { ...link, near: false };
  if (!link.lease) return note(away, 'Connection lost. The device goes on by itself.');
  const version = link.device.version + 1;
  return note(
    { ...away, lease: false, device: { on: false, version } },
    'Connection lost. The phone no longer answers for the pump.',
    `The lease has run out. Pump off, version ${version}.`,
  );
}

export function comeBack(link: Link): Link {
  if (link.near) return link;
  const missed = link.device.version - link.phone.version;
  return note(
    { ...link, near: true, phone: link.device },
    missed
      ? `Connected again. The phone goes from version ${link.phone.version} to ${link.device.version}.`
      : 'Connected again. Nothing has changed.',
  );
}
