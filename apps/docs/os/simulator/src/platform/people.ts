import { computed, signal } from '@joinbud/delta';
import { inject, service } from '@joinbud/di';
import type { Accent } from '../prism/tokens.ts';

/** Shown on the screen that asks for it, so that nobody has a reason to type one of their own. It protects nothing. */
export const DEMO_CODE = '1234';

/** Made up, like everything they own here. The order is the one on the login screen. */
export const people = [
  { id: 'noor', name: 'Noor', accent: 'garnet', code: DEMO_CODE },
  { id: 'mira', name: 'Mira', accent: 'glacier', code: DEMO_CODE },
  { id: 'guest', name: 'Guest', accent: 'azurite', code: null },
] as const satisfies readonly { id: string; name: string; accent: Accent; code: string | null }[];
export type Person = (typeof people)[number];
export type PersonId = Person['id'];
export const personOf = (id: PersonId): Person => people.find((p) => p.id === id)!;

/** Who is logged in, or chosen to log in next. A restart keeps the choice. */
export const People = service(
  () => {
    const current = signal<PersonId>('mira');
    return { current: current.asReadonly(), /** Only between sessions: see Session.end. */ choose: (id: PersonId) => current.set(id) };
  },
  { name: 'People', providedIn: 'root' },
);

/** State that each person has their own of. Whoever is current sees and changes only theirs. Call it while a service is created. */
export function own<T>(initial: (person: Person) => T) {
  const { current } = inject(People);
  const all = signal<Partial<Record<PersonId, T>>>({});
  const value = computed(() => { const id = current(); const theirs = all(); return Object.hasOwn(theirs, id) ? theirs[id] as T : initial(personOf(id)); });
  const set = (next: T) => all.update((old) => ({ ...old, [current.peek()]: next }));
  return { value, set, update: (change: (old: T) => T) => set(change(value.peek())) };
}
