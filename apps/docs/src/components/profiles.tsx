import type { CSSProperties } from 'react';
import edgeDark from '../../../../brand/logos/auris-edge-dark.svg';
import edgeLight from '../../../../brand/logos/auris-edge-light.svg';
import liteDark from '../../../../brand/logos/auris-lite-dark.svg';
import liteLight from '../../../../brand/logos/auris-lite-light.svg';
import microDark from '../../../../brand/logos/auris-micro-dark.svg';
import microLight from '../../../../brand/logos/auris-micro-light.svg';
import microPlusDark from '../../../../brand/logos/auris-micro-plus-dark.svg';
import microPlusLight from '../../../../brand/logos/auris-micro-plus-light.svg';
import nanoDark from '../../../../brand/logos/auris-nano-dark.svg';
import nanoLight from '../../../../brand/logos/auris-nano-light.svg';
import tokens from '../../../../brand/tokens/auris.tokens.json';
import { type Status, statusText } from '@/data/status';

const pictures = {
  nano: { light: nanoLight, dark: nanoDark },
  lite: { light: liteLight, dark: liteDark },
  micro: { light: microLight, dark: microDark },
  'micro-plus': { light: microPlusLight, dark: microPlusDark },
  edge: { light: edgeLight, dark: edgeDark },
};
/** What each profile is for, from the brand guidelines. */
const purposes = {
  nano: 'Minimal control and essential drivers',
  lite: 'Compact embedded control',
  micro: 'Connected microcontrollers',
  'micro-plus': 'More memory and capabilities',
  edge: 'Richer embedded and edge computing',
};

const states: Record<keyof typeof pictures, Status> = {
  nano: 'Works',
  lite: 'Works',
  micro: 'Works',
  'micro-plus': 'Planned',
  edge: 'Planned',
};

/** The five profiles, with the names, colours and flash budgets of the brand kit. */
export const profiles = (Object.keys(pictures) as Array<keyof typeof pictures>).map((id) => ({
  id,
  ...pictures[id],
  name: tokens.profiles[id].name,
  flash: tokens.profiles[id].flashTier,
  mark: tokens.profiles[id].mark,
  purpose: purposes[id],
  state: states[id],
}));

/** The family in one panel: each profile with its own logo and colour. */
export function ProfilePanel() {
  return (
    <ul className="au-panels au-family" data-count="5">
      {profiles.map((profile) => (
        <li
          key={profile.id}
          style={
            {
              '--au-mark': profile.mark,
              '--au-mark-text': `var(--auris-${profile.id}-text)`,
            } as CSSProperties
          }
        >
          <img src={profile.light} alt={profile.name} className="dark:hidden" />
          <img src={profile.dark} alt={profile.name} className="not-dark:hidden" />
          <p className="au-flash">{profile.flash}</p>
          <p className="au-purpose">{profile.purpose}</p>
          <p className="au-chip" data-state={profile.state}>
            {profile.state === 'Tested' ? 'Tested, comes next' : statusText[profile.state]}
          </p>
        </li>
      ))}
    </ul>
  );
}
