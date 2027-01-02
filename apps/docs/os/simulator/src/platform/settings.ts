import { computed, signal } from '@joinbud/delta';
import { inject, service } from '@joinbud/di';
import { defaultPreferences, type Preferences } from '../prism/tokens.ts';
import { own, People, personOf } from './people.ts';

/** These belong to the device and stay as they are when somebody else logs in. */
const shared = ['wifi', 'volume', 'brightness', 'saving'] as const satisfies readonly (keyof Preferences)[];
type Shared = Pick<Preferences, (typeof shared)[number]>;
const part = (from: Partial<Preferences>): Partial<Shared> => Object.fromEntries(shared.filter((key) => key in from).map((key) => [key, from[key]]));

/** Page-lifetime preferences. For now: in memory until there is storage. */
export const Settings = service(
  () => {
    const people = inject(People);
    const device = signal(part(defaultPreferences) as Shared);
    const theirs = own<Preferences>((person) => ({ ...defaultPreferences, accent: person.accent }));
    return {
      prefs: computed<Preferences>(() => ({ ...theirs.value(), ...device() })),
      patch(change: Partial<Preferences>) {
        device.update((old) => ({ ...old, ...part(change) }));
        theirs.update((old) => ({ ...old, ...change }));
      },
      /** How it looks. What the person switched on or pinned, and how they get around, is not appearance. */
      reset: () => theirs.update(({ pins, quiet, apps, navigation }) => ({ ...defaultPreferences, accent: personOf(people.current.peek()).accent, pins, quiet, apps, navigation })),
    };
  },
  { name: 'Settings', providedIn: 'root' },
);
