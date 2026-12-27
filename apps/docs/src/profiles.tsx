import type { CSSProperties } from 'react';
import edgeIcon from '../../../brand/icons/auris-edge-color.svg';
import liteIcon from '../../../brand/icons/auris-lite-color.svg';
import microIcon from '../../../brand/icons/auris-micro-color.svg';
import microPlusIcon from '../../../brand/icons/auris-micro-plus-color.svg';
import nanoIcon from '../../../brand/icons/auris-nano-color.svg';
import edgeDark from '../../../brand/logos/auris-edge-dark.svg';
import edgeLight from '../../../brand/logos/auris-edge-light.svg';
import liteDark from '../../../brand/logos/auris-lite-dark.svg';
import liteLight from '../../../brand/logos/auris-lite-light.svg';
import microDark from '../../../brand/logos/auris-micro-dark.svg';
import microLight from '../../../brand/logos/auris-micro-light.svg';
import microPlusDark from '../../../brand/logos/auris-micro-plus-dark.svg';
import microPlusLight from '../../../brand/logos/auris-micro-plus-light.svg';
import nanoDark from '../../../brand/logos/auris-nano-dark.svg';
import nanoLight from '../../../brand/logos/auris-nano-light.svg';
import tokens from '../../../brand/tokens/auris.tokens.json';

const pictures = {
  nano: { icon: nanoIcon, light: nanoLight, dark: nanoDark },
  lite: { icon: liteIcon, light: liteLight, dark: liteDark },
  micro: { icon: microIcon, light: microLight, dark: microDark },
  'micro-plus': { icon: microPlusIcon, light: microPlusLight, dark: microPlusDark },
  edge: { icon: edgeIcon, light: edgeLight, dark: edgeDark },
};
/** What each profile is for, from the brand guidelines. */
const purposes = {
  nano: 'Minimal control and essential drivers',
  lite: 'Compact embedded control',
  micro: 'Connected microcontrollers',
  'micro-plus': 'More memory and capabilities',
  edge: 'Richer embedded and edge computing',
};

export type Profile = (typeof profiles)[number];

/** The five profiles, with the names, colours and flash budgets of the brand kit. */
export const profiles = (Object.keys(pictures) as Array<keyof typeof pictures>).map((id) => ({
  id,
  ...pictures[id],
  name: tokens.profiles[id].name,
  short: tokens.profiles[id].name.replace('Auris ', ''),
  flash: tokens.profiles[id].flashTier,
  mark: tokens.profiles[id].mark,
  purpose: purposes[id],
  works: id === 'micro',
}));

/** A card for each profile, with its own logo and colour. */
export function ProfileCards() {
  return (
    <ul className="au-profile-cards">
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
          <div className="au-lockup">
            <img src={profile.light} alt={profile.name} className="dark:hidden" />
            <img src={profile.dark} alt={profile.name} className="not-dark:hidden" />
          </div>
          <p className="font-mono text-sm text-(--au-mark-text)">{profile.flash}</p>
          <p className="text-sm text-fd-muted-foreground">{profile.purpose}</p>
          <p className="au-status">{profile.works ? 'First target' : 'Roadmap'}</p>
        </li>
      ))}
    </ul>
  );
}
