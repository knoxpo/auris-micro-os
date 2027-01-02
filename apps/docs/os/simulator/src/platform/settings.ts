import { signal } from '@joinbud/delta';
import { service } from '@joinbud/di';
import { defaultPreferences, type Preferences } from '../prism/tokens.ts';

/** Page-lifetime preferences. For now: in memory until there is storage. */
export const Settings = service(
  () => {
    const prefs = signal<Preferences>(defaultPreferences);
    return {
      prefs: prefs.asReadonly(),
      patch: (change: Partial<Preferences>) => prefs.update((old) => ({ ...old, ...change })),
      /** How it looks. What the person switched on or pinned is not appearance. */
      reset: () => prefs.update(({ pins, quiet, wifi, volume, brightness, saving }) => ({ ...defaultPreferences, pins, quiet, wifi, volume, brightness, saving })),
    };
  },
  { name: 'Settings', providedIn: 'root' },
);
