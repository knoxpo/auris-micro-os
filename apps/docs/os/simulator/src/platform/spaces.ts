import { service } from '@joinbud/di';
import { add, nameProblem, shift, type Space } from '../core/spaces.ts';
import { own } from './people.ts';

/** Names and order of the workspaces. A restart keeps them; which windows are on them belongs to the boot. For now: in memory until there is storage. */
export const Spaces = service(
  () => {
    const list = own<readonly Space[]>(() => add([]));
    return {
      list: list.value,
      /** The new one, or undefined when there is no room for more. */
      add(): Space | undefined {
        const before = list.value.peek();
        const after = add(before);
        list.set(after);
        return after === before ? undefined : after.at(-1);
      },
      /** Returns why the name was refused. */
      rename(id: number, name: string): string | undefined {
        const problem = nameProblem(list.value.peek(), id, name);
        if (!problem) list.update((all) => all.map((s) => (s.id === id ? { ...s, name: name.trim() } : s)));
        return problem;
      },
      shift: (id: number, by: -1 | 1) => list.update((all) => shift(all, id, by)),
      remove: (id: number) => list.update((all) => (all.length > 1 ? all.filter((s) => s.id !== id) : all)),
    };
  },
  { name: 'Spaces', providedIn: 'root' },
);
